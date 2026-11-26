//! 日程页的离屏截图（`kb-app --fake --shots plan <目录>`，design/views.md「目标层级」，restyle-v3.md 第 5 节主人定的摆法）：
//! 假白板里手写两个长期、三个中期目标和九张排过优先级的卡（挂在中期下面，有的不挂），再照 assets/pages/plan.toml 建日程页；
//! 行由 views.rs 同一个出数函数当场算好。静止、点一个长期（中期那栏只亮它下面的）、再点一个中期（四象限只亮挂在它下面的）、
//! 拖四象限的卡到中期目标上（跟手浮起）、本周档，两种窗口。点亮筛选走窗口里同一条路：页面交出 (视图, 目标)，这里盖进行里（同 `Views::set_focus`）。

use std::sync::Arc;

use kb_domain::{view::Feeds, Id, Node, Relation, RelationKind, Snapshot, Status};
use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    chat::ChatPane,
    layers::{self, Pass},
    page::{Nav, Opens},
    plan_page::{In, PlanPage},
    shots::{Env, Shooter, SIZES},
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

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let day = "2026-11-26";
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
    crate::user_page_shots::add_page(&mut snap, &settings.page, 0x9a9e_0003, "日程", "plan", None);
    snap.rev = 1;
    let snap = Arc::new(snap);
    let feeds = crate::views::run(&snap, &settings, day, &[]);
    let mut s = Shooter::new(&snap, c.dir);
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let new = || Shot::new(&theme, &snap, &feeds, &settings.page, size);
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
        let mut sh = new();
        sh.click_week();
        sh.shoot(&mut s, &format!("{tag}-week"), Input::default());
    }
}

fn hover(p: [f32; 2]) -> Input {
    Input { pointer: Some(p), ..Input::default() }
}

struct Shot<'a> {
    theme: &'a Theme,
    snap: &'a Arc<Snapshot>,
    /// 行：点亮筛选盖在这份拷贝上。
    feeds: Feeds,
    cfg: &'a kb_command::PageSettings,
    size: (u32, u32, f64),
    ui: UiState,
    nav: Nav,
    pane: ChatPane,
    page: PlanPage,
    now: f64,
}

impl<'a> Shot<'a> {
    fn new(theme: &'a Theme, snap: &'a Arc<Snapshot>, feeds: &Feeds, cfg: &'a kb_command::PageSettings, size: (u32, u32, f64)) -> Self {
        let mut nav = Nav::new();
        nav.current = nav.rows.iter().position(|r| matches!(r.opens, Opens::Plan)).expect("页面表里有日程");
        let mut page = PlanPage::default();
        page.show();
        let mut sh = Shot { theme, snap, feeds: feeds.clone(), cfg, size, ui: UiState::default(), nav, pane: ChatPane::default(), page, now: 0.0 };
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
        let theme = self.theme;
        let (w, h, dpr) = self.size;
        let win = [w as f32, h as f32];
        let d = dpr as f32;
        let pass = Pass { theme, input: &input, dpr: d, now: self.now, reduced: false, win, search: None, zen: false };
        let f = In { theme, snap: self.snap, area: layers::board_area(theme, false, win, d), input: &input, dpr: d, feeds: &self.feeds, cfg: self.cfg, today: "2026-11-26" };
        let (pane, page, snap) = (&mut self.pane, &mut self.page, self.snap);
        let (_, out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| {
            ui.layer(layers::CHAT, |ui| pane.frame(ui, snap, theme, win, d, &[]));
            ui.layer(layers::USER_PAGE, |ui| page.frame(ui, &f));
        });
        self.page.handle(&out.events);
        self.page.take_requests();
        for (view, goal) in self.page.take_focus() {
            if let Some(feed) = self.feeds.get_mut(&view) {
                Arc::make_mut(feed).focus = goal;
            }
        }
        self.now += 1.0 / 60.0;
        out.list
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
