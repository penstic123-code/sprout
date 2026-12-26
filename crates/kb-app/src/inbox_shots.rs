//! 收集盒页的离屏截图（`kb-app --fake --shots inbox <目录>`，ui-redesign.md「收集盒规矩」）：
//! 假卡（今天 5 张：语音、照片、附件、便签、普通，三张带去处；昨天 3 张）、一块收集盒里的白板、昨晚整理 4 张，直接装进页面（截图没有命令线程）。
//! 每种窗口出平铺四个时段（今天 / 本周 / 本月 / 更早）的时间线：默认全开、折起一段、滚下去、时段头和普通卡悬停、昨晚整理展开；
//! 再出一个窄窗口和按主题分的几张。每帧和窗口里同一条路：layers::run 一帧里聊天面板 + 收集盒那一层 + 导航。

use std::sync::Arc;

use chrono::{Local, TimeZone};
use kb_domain::{Id, Snapshot, region::Region};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    chat::ChatPane,
    inbox_page::{Board, Dest, Group, Inbox, InboxPage, Item, Last, Placed},
    overlays::{Overlay, PageIn},
    page::{Nav, Opens},
    shots::{Rig, Env, SIZES, Shooter},
};

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    let snap = Arc::new(regions());
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut sh = Shot::spread(&theme, size, snap.clone());
        sh.shoot(&mut s, &format!("{tag}-inbox"));
        assert_eq!(sh.inbox.drawer_count(), 4);
        // 折起「今天」，下面「本周」「本月」紧接着露出来；再往下滚。
        sh.inbox.toggle_node(0);
        sh.shoot(&mut s, &format!("{tag}-fold"));
        sh.scroll(420.0);
        sh.shoot(&mut s, &format!("{tag}-down"));
        // 折起「今天」后「本周」露在上面：指针停在时段头上、停在没有角注行的普通文字卡上（悬停钮坐右上角，不压字）。
        let mut sh = Shot::spread(&theme, size, snap.clone());
        sh.step(&Input::default());
        sh.inbox.toggle_node(0);
        sh.shoot(&mut s, &format!("{tag}-bare"));
        sh.pointer = Some(middle(sh.inbox.title_at(1)));
        sh.shoot(&mut s, &format!("{tag}-node-hover"));
        let bare = sh.inbox.bare_card_at();
        assert_ne!(bare, [0.0; 4]);
        sh.pointer = Some(middle(bare));
        sh.shoot(&mut s, &format!("{tag}-bare-hover"));
        use crate::{cross_drop::Source, overlays::Effect};
        let flash = middle(sh.cover.nav.rect_of(Opens::Cards).unwrap());
        sh.step(&Input { pointer: Some(middle(bare)), pressed: true, down: true, ..Input::default() });
        let held = Input { pointer: Some(flash), down: true, ..Input::default() };
        for _ in 0..30 {
            sh.step(&held);
            assert!(!sh.last.iter().any(|e| matches!(e, Effect::HandOffDrag(_) | Effect::Go(_))));
        }
        let (list, _) = sh.step(&held);
        assert!(sh.inbox.carrying());
        s.save(&format!("{tag}-drop-flash"), &list, [size.0, size.1]);
        sh.step(&Input { pointer: Some(flash), released: true, ..Input::default() });
        assert!(sh.last.iter().any(|e| matches!(e, Effect::DropCards(Source::Inbox, cards, p) if cards.len() == 1 && *p == flash)));
        let receipt = crate::notice::Receipt::new("已加入闪卡", Some(crate::float_window::Peek::Card(id(1))), &serde_json::json!({"op": "example"}));
        sh.cover.nav.notice.saved(receipt);
        sh.pointer = None;
        sh.shoot(&mut s, &format!("{tag}-drop-saved"));
        let mut sh = Shot::spread(&theme, size, snap.clone());
        sh.inbox.last_open = true;
        sh.shoot(&mut s, &format!("{tag}-last"));
    }
    // 窄窗口：列宽自适应。
    let mut sh = Shot::spread(&theme, (900, 760, 1.0), snap.clone());
    sh.shoot(&mut s, "900x760-inbox");
    sh.inbox.toggle_node(0);
    sh.shoot(&mut s, "900x760-fold");
    let mut sh = Shot::new(&theme, SIZES[0], snap, Group::Topics);
    sh.shoot(&mut s, "1280x800-topics");
    sh.pointer = Some(middle(sh.inbox.face_at(2)));
    sh.shoot(&mut s, "1280x800-topics-hover");
    sh.pointer = None;
    sh.inbox.toggle_node(0);
    sh.shoot(&mut s, "1280x800-topics-fold");
    // 最小窗口、聊天栏拖到最宽。
    let mut sh = Shot::spread(&theme, crate::shots::NARROW, Arc::new(regions()));
    sh.wide_chat = true;
    sh.shoot(&mut s, "800x560-wide-chat");
}

fn middle(r: kb_scene::draw::Rect) -> [f32; 2] {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

struct Shot<'a> {
    theme: &'a Theme,
    size: (u32, u32, f64),
    cover: Rig,
    inbox: InboxPage,
    wide_chat: bool,
    snap: Arc<Snapshot>,
    now: f64,
    /// 截图时指针停在哪（None = 没有指针）。
    pointer: Option<[f32; 2]>,
    last: Vec<crate::overlays::Effect>,
}

impl<'a> Shot<'a> {
    fn new(theme: &'a Theme, size: (u32, u32, f64), snap: Arc<Snapshot>, group: Group) -> Self {
        let mut nav = Nav::new();
        nav.mark(Opens::Inbox);
        let mut inbox = InboxPage::default();
        inbox.show();
        inbox.group = group;
        let (data, last) = fake(group);
        inbox.fill(data, last, 0);
        let pane = ChatPane { inbox_count: Some(1), ..ChatPane::default() };
        Shot { theme, size, cover: Rig::new(nav, pane), inbox, snap, now: 0.0, pointer: None, wide_chat: false, last: Vec::new() }
    }

    /// 时间视图跨很多日子的一份：今年几个月（本月几周）和往年两年。
    fn spread(theme: &'a Theme, size: (u32, u32, f64), snap: Arc<Snapshot>) -> Self {
        let mut sh = Shot::new(theme, size, snap, Group::Created);
        let (mut data, last) = fake(Group::Created);
        let days: [(i32, u32, u32, u64); 17] = [
            (2026, 11, 20, 2), (2026, 11, 17, 3), (2026, 11, 12, 4), (2026, 11, 9, 1), (2026, 11, 1, 2),
            (2026, 10, 21, 3), (2026, 10, 5, 1), (2026, 9, 14, 2), (2026, 8, 3, 1), (2026, 6, 18, 2), (2026, 3, 2, 1), (2026, 1, 9, 1),
            (2025, 12, 30, 3), (2025, 12, 2, 2), (2025, 9, 8, 2), (2025, 2, 14, 1), (2024, 7, 7, 2),
        ];
        let mut n = 200;
        for (y, m, day, count) in days {
            let ts = Local.with_ymd_and_hms(y, m, day, 10, 0, 0).single().map_or(0, |t| t.timestamp());
            let ids: Vec<Id> = (0..count)
                .map(|k| {
                    n += 1;
                    let mut it = data.items[5].clone();
                    (it.id, it.ts, it.title) = (id(n), ts - k as i64 * 600, format!("{m} 月 {day} 日记的第 {} 条", k + 1));
                    it.dest = (k == 1).then(|| data.items[0].dest.clone()).flatten();
                    let new = it.id;
                    data.items.push(it);
                    new
                })
                .collect();
            data.groups.push((Some(format!("{y}-{m:02}-{day:02}")), ids));
        }
        data.waiting = data.items.len();
        sh.inbox.fill(data, last, 0);
        sh
    }

    /// 滚轮滚一下（正数往下看）。
    fn scroll(&mut self, by: f32) {
        self.step(&Input::default());
        let mid = Some([self.size.0 as f32 * 0.7, self.size.1 as f32 / 2.0]);
        self.step(&Input { pointer: mid, wheel: by * self.size.2 as f32, ..Input::default() });
    }

    fn step(&mut self, input: &Input) -> (kb_scene::DrawList, bool) {
        let f = PageIn { now: self.now, unix: now(), ..crate::shots::page_in(self.theme, &self.snap, input, self.size) };
        let f = if self.wide_chat {
            let (pane, f) = crate::shots::widest_chat(f);
            self.cover.pane.width = pane.width;
            self.cover.pane.narrow = true;
            self.cover.pane.folded = false;
            f
        } else {
            f
        };
        self.cover.nav.zones.source = self.inbox.carrying().then_some(crate::cross_drop::Source::Inbox);
        let inbox = &mut self.inbox;
        let (out, busy) = self.cover.frame(&f, false, |ui| inbox.frame(ui, &f));
        self.inbox.handle(&out.events, &f);
        self.last = self.inbox.take();
        self.now += 1.0 / 60.0;
        (out.list, busy || out.animating)
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str) {
        let input = Input { pointer: self.pointer, ..Input::default() };
        for _ in 0..120 {
            if !self.step(&input).1 {
                break;
            }
        }
        let (list, _) = self.step(&input);
        s.save(name, &list, [self.size.0, self.size.1]);
    }
}

/// 截图里的"现在"：2026-11-25 21:30（本地时间），"今天""昨天""刚才"按它算。
pub fn now() -> i64 {
    at(25, 21, 30)
}

fn at(day: u32, h: u32, m: u32) -> i64 {
    Local.with_ymd_and_hms(2026, 11, day, h, m, 0).single().map_or(0, |t| t.timestamp())
}

fn id(n: u64) -> Id {
    Id(0x1b0c_0000 + n as u128)
}

/// 三块区域（读书、写作、工作），各写一个色板：去处色签、昨晚整理的小签按它取色。
pub fn regions() -> Snapshot {
    let mut snap = Snapshot::default();
    for (n, name, tint) in [(1, "读书", "violet"), (2, "写作", "lime"), (3, "工作", "teal")] {
        snap.regions.insert(id(n), Region { id: id(n), name: name.into(), bounds: [0.0; 4], style: Some(format!("tint = \"{tint}\"")), page: None });
    }
    snap
}

/// 基准：收集盒页装一千张卡（四个时段都开着）来回滚 `PAN_FRAMES` 帧，每帧交一份清单。
pub(crate) fn pan(theme: &Theme, size: (u32, u32, f64), sink: &mut dyn FnMut(kb_scene::DrawList)) {
    let snap = Arc::new(regions());
    let mut sh = Shot::new(theme, size, snap, Group::Created);
    let items: Vec<Item> = (0..1000u64)
        .map(|n| Item { id: id(1000 + n), title: format!("第 {n} 张"), kind: "note".into(), ts: now() - n as i64 * 3600, text: "文庙那边每周六早上有旧书摊，七点开始。".into(), file: None, dest: None, tint: None })
        .collect();
    let groups = items.chunks(20).enumerate().map(|(d, c)| (Some(format!("2026-10-{:02}", d % 28 + 1)), c.iter().map(|i| i.id).collect())).collect();
    sh.inbox.fill(Inbox { waiting: items.len(), items, groups, boards: Vec::new() }, Last::default(), 1);
    for k in 0..crate::shots::PAN_FRAMES {
        sink(sh.step(&crate::shots::pan_wheel(size, k)).0);
    }
}

pub fn fake(group: Group) -> (Inbox, Last) {
    let dest = |r: u64, name: &str| Some(Dest { region: id(r), name: name.into(), at: [0.0, 0.0] });
    let item = |n: u64, title: &str, kind: &str, ts: i64, text: &str, file: Option<&str>, dest: Option<Dest>| Item {
        id: id(n),
        title: title.into(),
        kind: kind.into(),
        ts,
        text: text.into(),
        file: file.map(str::to_string),
        dest,
        tint: None,
    };
    let items = vec![
        item(10, "周六去旧书市", "note", now() - 60, "文庙那边每周六早上有旧书摊，七点开始，九点以后好书就没了。", None, dest(1, "读书")),
        item(11, "转折那段", "audio", at(25, 18, 40), "转折那段，也许不写搬家，写把钥匙交出去的那一下。", None, dest(2, "写作")),
        item(12, "访谈加一问：你上次整理笔记是什么时候？", "note", at(25, 14, 5), "", None, dest(3, "工作")),
        item(13, "图书馆三楼的窗", "photo", at(25, 11, 20), "", None, None),
        item(14, "季度复盘模板", "note", at(25, 9, 30), "", Some("复盘模板.pdf"), None),
        item(20, "债务与风险", "note", at(24, 22, 10), "城投公司的债说到底是地方政府的隐性负债，规模比账面大得多。", None, None),
        item(21, "开头：从一张旧车票写起", "note", at(24, 16, 0), "那张车票夹在旧书里，日期是十年前的冬天。", None, None),
        item(22, "跑鞋送去换底", "note", at(24, 8, 45), "周四前。", None, None),
    ];
    let ids = |r: std::ops::Range<usize>| items[r].iter().map(|i| i.id).collect::<Vec<_>>();
    let groups = match group {
        Group::Created => vec![(Some("2026-11-25".into()), ids(0..5)), (Some("2026-11-24".into()), ids(5..8))],
        Group::Topics => vec![(Some("读书".into()), vec![items[0].id, items[5].id]), (None, vec![items[3].id, items[4].id, items[7].id]), (Some("写作".into()), vec![items[1].id, items[6].id]), (Some("工作".into()), vec![items[2].id])],
    };
    let boards = vec![Board { region: id(9), name: "置身事内".into(), count: 3, first: id(90), ts: at(25, 15, 20), book: None, frame: None }];
    let placed = [("土地财政是发动机", 1, "读书"), ("图书馆三楼", 1, "读书"), ("结构：三段一转折", 2, "写作"), ("访谈 5 位用户", 3, "工作")];
    let last = Last { at: Some(at(24, 23, 2)), placed: placed.iter().enumerate().map(|(i, (t, r, n))| Placed { op: format!("op{i}"), title: (*t).into(), region: id(*r), name: (*n).into(), tint: None }).collect() };
    (Inbox { waiting: items.len(), items, groups, boards }, last)
}
