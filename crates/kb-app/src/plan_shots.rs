//! 日程页的离屏截图（`kb-app --fake --shots plan <目录>`，design/views.md「目标层级」，restyle-v3.md 第 5 节主人定的摆法）：
//! 假白板里手写两个长期、三个中期目标和九张排过优先级的卡（挂在中期下面，有的不挂），再照 assets/pages/plan.toml 建日程页；
//! 行由 views.rs 同一个出数函数当场算好。静止、点一个长期（中期那栏只亮它下面的）、再点一个中期（四象限只亮挂在它下面的）、
//! 拖四象限的卡到中期目标上（跟手浮起）、本周档（含重叠的事件、现在线、拖事件、拖底边、把待安排的卡拖进格子），两种窗口。点亮筛选走窗口里同一条路：页面交出 (视图, 目标)，这里盖进行里（同 `Views::set_focus`）。

use std::sync::Arc;

use kb_domain::{view::Feeds, Id, Node, Relation, RelationKind, Snapshot, Status};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    chat::ChatPane,
    layers,
    page::{Nav, Opens},
    overlays::{Effect, Overlay, PageIn},
    plan_page::PlanPage,
    shots::{Rig, DAY, Env, Shooter, SIZES},
};

/// (标题, horizon, 父的下标, 属性)：horizon 空 = 待办。前五个是目标：下标 0、1 长期，2、3、4 中期。
const GOALS: [(&str, &str, Option<usize>, &[(&str, &str)]); 14] = [
    ("成为能独立出书的作者", "long", None, &[("color", "violet")]),
    ("身体比去年好", "long", None, &[]),
    ("读完 24 本书", "mid", Some(0), &[]),
    ("年终长文 6,000 字", "mid", Some(0), &[]),
    ("每周跑 3 次", "mid", Some(1), &[]),
    ("本月读完《百年孤独》", "short", Some(2), &[("urgency", "0.80"), ("importance", "0.72"), ("due", "2026-12-05")]),
    ("整理书单", "", Some(2), &[("urgency", "0.20"), ("importance", "0.78")]),
    ("列出长文提纲", "short", Some(3), &[("urgency", "0.90"), ("importance", "0.90"), ("due", "2026-11-30")]),
    ("写第一节", "", Some(3), &[("urgency", "0.62"), ("importance", "0.82"), ("done", "false")]),
    ("周六跑 8 公里", "", Some(4), &[("urgency", "0.72"), ("importance", "0.36")]),
    ("记一周饮食", "short", Some(4), &[("urgency", "0.30"), ("importance", "0.62")]),
    ("报税", "", None, &[("urgency", "0.86"), ("importance", "0.18"), ("due", "2026-12-01")]),
    ("换灯泡", "", None, &[("urgency", "0.18"), ("importance", "0.14")]),
    ("回邮件", "", None, &[("urgency", "0.54"), ("importance", "0.40")]),
];

/// 本周的事件（标题, 周几（0 = 周一）, 开始, 结束（时:分）, 落在第几块白板上取区域色）：周四是今天，下午有三个重叠的。
const EVENTS: [(&str, u32, &str, &str, usize); 12] = [
    ("读《置身事内》第 3 章", 0, "09:00", "10:30", 0),
    ("年终长文 写开头", 0, "14:00", "16:00", 1),
    ("设计心理学 课", 1, "10:00", "11:30", 2),
    ("跑步 5 公里", 1, "19:00", "19:45", 3),
    ("访谈 5 位用户", 2, "09:30", "11:00", 4),
    ("读第 4 章", 3, "09:00", "10:30", 0),
    ("整理竞品笔记", 3, "13:00", "14:30", 4),
    ("雨后的梧桐", 3, "13:00", "13:30", 1),
    ("跑步 5 公里", 3, "14:00", "14:20", 3),
    ("发布 0.3 版本", 4, "10:00", "12:00", 4),
    ("小屋：量厨房吊柜", 5, "10:00", "11:30", 2),
    ("跑步 5 公里", 6, "08:30", "09:15", 3),
];

/// 假白板和行：截图和基准（bench_pages.rs）共用。
struct World {
    snap: Arc<Snapshot>,
    feeds: Feeds,
    settings: kb_command::Settings,
    ids: Vec<Id>,
    events: Vec<Id>,
}

fn world() -> World {
    let settings = crate::vault::default_settings();
    let mut snap = crate::fake::flat(8);
    let ids: Vec<Id> = (0..GOALS.len()).map(|i| Id(0x9a9e_1000 + i as u128)).collect();
    for (i, (title, horizon, parent, props)) in GOALS.iter().enumerate() {
        snap.nodes.insert(ids[i], Node { id: ids[i], kind: "note".into(), status: Status::Draft, title: (*title).into(), body: String::new(), aliases: vec![] });
        let mut list: Vec<(String, String)> = props.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
        if !horizon.is_empty() {
            list.push(("horizon".into(), (*horizon).into()));
        }
        if !list.is_empty() {
            snap.props.insert(ids[i], list);
        }
        if let Some(p) = parent {
            snap.relations.push(Relation::new(ids[*p], ids[i], RelationKind::Contains));
        }
    }
    // 本周从周一 2026-11-23 起；事件落在白板上（区域色签从那块白板取）。
    let mut regions: Vec<Id> = snap.regions.keys().copied().collect();
    regions.sort();
    let events: Vec<Id> = (0..EVENTS.len()).map(|i| Id(0x9a9e_2000 + i as u128)).collect();
    for (i, (title, d, from, to, r)) in EVENTS.iter().enumerate() {
        let id = events[i];
        snap.nodes.insert(id, Node { id, kind: "note".into(), status: Status::Draft, title: (*title).into(), body: String::new(), aliases: vec![] });
        let date = format!("2026-11-{}", 23 + d);
        snap.props.insert(id, vec![("due".into(), format!("{date} {from}")), ("end".into(), format!("{date} {to}"))]);
        snap.instances.push(kb_domain::Instance { id: Id(0x9a9e_3000 + i as u128), node: id, region: regions[r % regions.len()], parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None });
    }
    crate::user_page_shots::add_page(&mut snap, &settings.page, 0x9a9e_0003, "日程", "plan", None);
    snap.rev = 1;
    let snap = Arc::new(snap);
    let mut feeds = crate::views::run(&snap, &settings, DAY, &Default::default(), &Default::default());
    // 现在是周四 15:40（views.rs 平时每分钟盖真的）。
    crate::shots::pin_clock(feeds.values_mut());
    World { snap, feeds, settings, ids, events }
}

/// 基准：日程页（周历 + 待安排）来回滚 `PAN_FRAMES` 帧，每帧交一份清单。
pub(crate) fn pan(theme: &Theme, size: (u32, u32, f64), sink: &mut dyn FnMut(kb_scene::DrawList)) {
    let w = world();
    let mut sh = Shot::new(theme, &w.snap, &w.feeds, &w.settings, size);
    sh.click_week();
    for k in 0..crate::shots::PAN_FRAMES {
        sink(sh.step(crate::shots::pan_wheel(size, k)));
    }
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let World { snap, feeds, settings, ids, events } = world();
    let mut s = Shooter::new(&snap, c.dir);
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let new = || Shot::new(&theme, &snap, &feeds, &settings, size);
        let mut sh = new();
        sh.shoot(&mut s, &format!("{tag}-plan"), Input::default());
        // 点第一个长期：中期那栏只亮它下面的；再点长期下露出来的中期：四象限只亮挂在它下面的。
        sh.click_card(ids[0]);
        sh.shoot(&mut s, &format!("{tag}-long"), Input::default());
        sh.click_card(ids[3]);
        sh.shoot(&mut s, &format!("{tag}-mid"), Input::default());
        // 拖四象限的"换灯泡"到"每周跑 3 次"上：卡跟手浮起（松手才挂，截图没有命令线程）。
        let (from, to) = (sh.center(ids[12]), sh.center(ids[4]));
        sh.drag(&mut s, &format!("{tag}-drag"), from, to);
        // 本周档：静止、拖一个事件到别的天（吸 15 分钟、跟手浮起）、拖底边拉长、把待安排的卡拖进格子。
        let mut sh = new();
        sh.click_week();
        sh.shoot(&mut s, &format!("{tag}-week-top"), Input::default());
        // 滚到待安排贴着顶：待安排的卡和周历的格子同屏，下面的拖都在这个位置。
        sh.scroll_to(ids[8]);
        sh.shoot(&mut s, &format!("{tag}-week"), Input::default());
        let (from, to) = (sh.center(events[0]), sh.center(events[4]));
        sh.drag(&mut s, &format!("{tag}-week-move"), from, [to[0] + 40.0, to[1] + 70.0]);
        let r = sh.page.card(events[6]).expect("事件在画面里");
        let grip = [(r[0] + r[2]) / 2.0, r[3] - 2.0];
        sh.drag(&mut s, &format!("{tag}-week-resize"), grip, [grip[0], grip[1] + 60.0]);
        sh.drag(&mut s, &format!("{tag}-week-todo"), sh.center(ids[8]), [to[0] + 200.0, to[1] + 130.0]);
        // 滚到底：下午重叠的三个事件和现在线。
        sh.step(Input { pointer: Some(to), wheel: 5000.0, ..Input::default() });
        sh.shoot(&mut s, &format!("{tag}-week-end"), Input::default());
        write(&theme, &snap, &feeds, &settings, size, &mut s, &tag);
    }
}

/// 就地增删改（主人 2026-11-27）：离屏没有命令线程和 egui，写请求由 `Shot::apply` 当场改快照、重出行；字用 `type_in` 放进去。
/// 依次：四象限点空处新写（光标处的位置换成重要 / 紧急）→ 回车接着写 → 长期栏点＋写一个目标 → 勾一张卡 → 改一张卡的字 → 右键菜单 → 删除 → 本周档点周历空格子新写。
fn write(theme: &Theme, snap: &Arc<Snapshot>, feeds: &Feeds, settings: &kb_command::Settings, size: (u32, u32, f64), s: &mut Shooter, tag: &str) {
    let mut sh = Shot::new(theme, snap, feeds, settings, size);
    let block = |sh: &Shot, i: usize| sh.page.blocks()[i];
    // 点四象限左上（排时间）的空处：新写一项就在点的地方。
    let (bid, r) = block(&sh, 2);
    let at = [r[0] + (r[2] - r[0]) * 0.18, r[1] + (r[3] - r[1]) * 0.30];
    sh.click(at);
    assert!(sh.page.editing(), "点空处没开始新写");
    sh.page.type_in("给妈妈打电话");
    sh.shoot(s, &format!("{tag}-add-quad"), Input::default());
    // 回车：存了，纸往下挪一行接着写。
    sh.enter();
    sh.page.type_in("订周日的花");
    sh.shoot(s, &format!("{tag}-add-next"), Input::default());
    sh.enter();
    sh.page.back();
    // 长期栏的＋：写一个目标。
    let (long, _) = block(&sh, 0);
    let plus = sh.page.plus_rect(long).expect("块有＋");
    sh.click(mid(plus));
    // 钮的点击事件晚一帧到，再走一帧页面才收到。
    sh.step(Input::default());
    assert!(sh.page.editing(), "点＋没开始新写");
    sh.page.type_in("学会游泳");
    sh.shoot(s, &format!("{tag}-add-long"), Input::default());
    sh.enter();
    sh.page.back();
    // 勾：四象限里"整理书单"左边的圈；做完的淡着划线，还在原处。
    let r = sh.page.card(Id(0x9a9e_1006)).expect("卡在画面里");
    sh.click([r[0] + 12.0 * size.2 as f32, (r[1] + r[3]) / 2.0]);
    sh.shoot(s, &format!("{tag}-tick"), Input::default());
    // 改字：点"换灯泡"的字。
    let r = sh.page.card(Id(0x9a9e_100c)).expect("卡在画面里");
    sh.click([r[2] - 16.0 * size.2 as f32, (r[1] + r[3]) / 2.0]);
    assert!(sh.page.editing(), "点字没进入改");
    sh.page.type_in("换走廊的灯泡");
    sh.shoot(s, &format!("{tag}-edit"), Input::default());
    sh.enter();
    // 右键菜单。
    let r = sh.page.card(Id(0x9a9e_100b)).expect("卡在画面里");
    let p = [r[2] - 16.0 * size.2 as f32, (r[1] + r[3]) / 2.0];
    sh.step(hover(p));
    sh.step(Input { pointer: Some(p), context: true, ..Input::default() });
    sh.shoot(s, &format!("{tag}-menu"), hover(p));
    let _ = bid;
    // 本周档：点周历的空格子新写（日期时刻取点的格子）、待安排的＋。
    let mut sh = Shot::new(theme, snap, feeds, settings, size);
    sh.click_week();
    let (cal, r) = block(&sh, 3);
    sh.click([r[0] + (r[2] - r[0]) * 0.55, r[1] + (r[3] - r[1]) * 0.45]);
    sh.page.type_in("和房东签合同");
    sh.shoot(s, &format!("{tag}-add-week"), Input::default());
    sh.enter();
    sh.page.back();
    let _ = cal;
    let (todo, _) = block(&sh, 2);
    let plus = sh.page.plus_rect(todo).expect("块有＋");
    sh.click(mid(plus));
    // 钮的点击事件晚一帧到，再走一帧页面才收到。
    sh.step(Input::default());
    assert!(sh.page.editing(), "点＋没开始新写");
    sh.page.type_in("买一盏台灯");
    sh.shoot(s, &format!("{tag}-add-todo"), Input::default());
    sh.enter();
    sh.page.back();
    sh.shoot(s, &format!("{tag}-week-added"), Input::default());
}

fn mid(r: kb_scene::draw::Rect) -> [f32; 2] {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

fn hover(p: [f32; 2]) -> Input {
    Input { pointer: Some(p), ..Input::default() }
}

struct Shot<'a> {
    theme: &'a Theme,
    /// 写请求当场改在这份上（离屏没有命令线程）。
    snap: Arc<Snapshot>,
    settings: &'a kb_command::Settings,
    /// 行：点亮筛选盖在这份拷贝上。
    feeds: Feeds,
    comps: crate::comps::Parsed,
    size: (u32, u32, f64),
    cover: Rig,
    page: PlanPage,
    now: f64,
}

impl<'a> Shot<'a> {
    fn new(theme: &'a Theme, snap: &Arc<Snapshot>, feeds: &Feeds, settings: &'a kb_command::Settings, size: (u32, u32, f64)) -> Self {
        let mut nav = Nav::new();
        nav.mark(Opens::Plan);
        let mut page = PlanPage::default();
        page.show();
        let mut sh = Shot { theme, snap: snap.clone(), settings, feeds: feeds.clone(), comps: crate::comps::parse(snap), size, cover: Rig::new(nav, ChatPane::default()), page, now: 0.0 };
        // 先画一帧：块的矩形、命中表有了，后面才指得准。
        sh.step(Input::default());
        sh
    }

    /// 卡 node 画出来的屏幕中心。
    fn center(&self, node: Id) -> [f32; 2] {
        let r = self.page.card(node).expect("这张卡在画面里");
        [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
    }

    fn step(&mut self, input: Input) -> kb_scene::DrawList {
        let f = PageIn { feeds: &self.feeds, comps: &self.comps, cfg: &self.settings.page, today: DAY, now: self.now, ..crate::shots::page_in(self.theme, &self.snap, &input, self.size) };
        let page = &mut self.page;
        let (out, _) = self.cover.frame(&f, false, |ui| page.frame(ui, &f));
        self.page.handle(&out.events, &f);
        for e in self.page.take() {
            match e {
                Effect::Light(view, goal) => {
                    if let Some(feed) = self.feeds.get_mut(&view) {
                        Arc::make_mut(feed).focus = goal;
                    }
                }
                Effect::Send(req) => self.apply(req),
                _ => {}
            }
        }
        self.now += 1.0 / 60.0;
        out.list
    }

    /// 命令线程的替身：把写请求改在快照上、重出行（只认这个页面发的几种）。
    fn apply(&mut self, req: crate::ops::Request) {
        use crate::ops::Request;
        let mut snap = (*self.snap).clone();
        match req {
            Request::Act("create", a) => {
                let id = Id(0x9a9e_4000 + snap.nodes.len() as u128);
                let title = a["title"].as_str().unwrap_or_default();
                snap.nodes.insert(id, Node { id, kind: "note".into(), status: Status::Draft, title: title.into(), body: String::new(), aliases: vec![] });
                let props: Vec<(String, String)> = a["props"].as_str().unwrap_or_default().lines().filter_map(|l| l.split_once(':')).map(|(k, v)| (k.into(), v.trim().into())).collect();
                snap.props.insert(id, props);
            }
            Request::Act("patch", a) => {
                let id: Id = serde_json::from_value(a["node"].clone()).expect("id");
                snap.nodes.get_mut(&id).expect("卡在").title = a["title"].as_str().unwrap_or_default().into();
            }
            Request::Act("delete", a) => {
                let ids: Vec<Id> = serde_json::from_value(a["nodes"].clone()).expect("ids");
                for id in ids {
                    snap.nodes.remove(&id);
                    snap.props.remove(&id);
                }
            }
            Request::SetProps { nodes, props } => {
                for n in nodes {
                    let list = snap.props.entry(n).or_default();
                    for (k, v) in &props {
                        match list.iter_mut().find(|(o, _)| o == k) {
                            Some(slot) => slot.1 = v.clone(),
                            None => list.push((k.clone(), v.clone())),
                        }
                    }
                }
            }
            _ => return,
        }
        snap.rev += 1;
        self.snap = Arc::new(snap);
        self.feeds = crate::views::run(&self.snap, self.settings, DAY, &Default::default(), &Default::default());
        crate::shots::pin_clock(self.feeds.values_mut());
    }

    /// 回车（手上那一项的一行高取这帧纸的高）。
    fn enter(&mut self) {
        let h = self.theme.ui_style("plan_item", &[]).size[1] * self.size.2 as f32;
        self.page.enter(h);
        self.step(Input::default());
        self.step(Input::default());
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str, input: Input) {
        // 命中表用上一帧的：同一个指针先画两帧，悬停才认得出。
        self.step(Input { pressed: false, released: false, ..input.clone() });
        let list = self.step(input);
        s.save(name, &list, [self.size.0, self.size.1]);
    }

    /// 按住 from、拖到 to（停在半路不松手）存一张，再松手。
    fn drag(&mut self, s: &mut Shooter, name: &str, from: [f32; 2], to: [f32; 2]) {
        self.step(hover(from));
        self.step(hover(from));
        self.step(Input { pointer: Some(from), down: true, pressed: true, ..Input::default() });
        let mid = [from[0] + (to[0] - from[0]) * 0.5, from[1] + (to[1] - from[1]) * 0.5];
        self.step(Input { pointer: Some(mid), down: true, ..Input::default() });
        let list = self.step(Input { pointer: Some(to), down: true, ..Input::default() });
        s.save(name, &list, [self.size.0, self.size.1]);
        self.step(Input { pointer: Some(to), released: true, ..Input::default() });
        self.step(Input::default());
    }

    /// 滚到卡 node 贴着页面顶（留一点边）。
    fn scroll_to(&mut self, node: Id) {
        let at = self.center(node);
        let area = layers::board_area(self.theme, layers::chat_open(self.theme), [self.size.0 as f32, self.size.1 as f32], self.size.2 as f32);
        self.step(Input { pointer: Some(at), wheel: at[1] - area[1] - 90.0 * self.size.2 as f32, ..Input::default() });
        self.step(Input::default());
    }

    fn click_card(&mut self, node: Id) {
        let p = self.center(node);
        self.click(p);
    }

    /// 点顶行开关的"本周"（右半）。
    fn click_week(&mut self) {
        let r = self.page.mode_rect().expect("顶行有开关");
        self.click([r[0] + (r[2] - r[0]) * 0.75, (r[1] + r[3]) / 2.0]);
    }

    fn click(&mut self, p: [f32; 2]) {
        self.step(hover(p));
        self.step(hover(p));
        self.step(Input { pointer: Some(p), down: true, pressed: true, ..Input::default() });
        self.step(Input { pointer: Some(p), released: true, ..Input::default() });
        self.step(Input::default());
    }
}
