//! 自建页面的离屏截图（`kb-app --fake --shots home <目录>`，design/views.md「页面」，对照样张 `?s=home&v=j`）：
//! 假白板的卡写上 due / done（fake::with_views），再照 assets/pages/home.toml 建主页（和 update_page 同一个换算函数），另加一张"规划"页；
//! 行由 views.rs 同一个出数函数当场算好。静止、指着一块（拿掉钮 + 改大小角标）、拖着一块（跟手 + 落点淡底 + 下面的被推开）、
//! 拉角改大小、"规划"页；热力图、闪卡待复习、最近在读那一页（有数据、空的各一张）、它上面的选面板弹窗（加一块、切换内容），两种窗口。每帧和窗口里同一条路：layers::run 一帧里聊天面板 + 页面那一层 + 导航。

use std::sync::Arc;

use kb_command::page_template;
use kb_domain::{Id, Region, Snapshot, view::Feeds};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    chat::ChatPane,
    overlays::{Overlay, PageIn},
    page::{Nav, Opens},
    shots::{Rig, DAY, Env, SIZES, Shooter},
    panel_rows::Material,
    recall_page::Decks,
    user_page::UserPages,
};

/// 假白板和行：截图和基准（bench_pages.rs）共用。with_sheet 是只有一块表格的页面（顶替主页出现在导航上）。
struct World {
    snap: Arc<Snapshot>,
    with_sheet: Arc<Snapshot>,
    feeds: Feeds,
    settings: kb_command::Settings,
}

fn world() -> World {
    let (today, day) = (crate::shots::today(), DAY);
    let settings = crate::vault::default_settings();
    let mut snap = crate::fake::flat(60);
    crate::fake::with_views(&mut snap, [0.0, 0.0], today);
    crate::fake::with_home(&mut snap, today);
    add_page(&mut snap, &settings.page, 0x9a9e_0001, "主页", "home", None);
    let plan = r#"{ "kind": "view", "at": [0, 0], "size": [12, 8], "data": { "title": "目标", "show": "table", "query": { "filter": [{ "key": "due", "op": "exists" }] }, "columns": ["due", "area"] } }"#;
    add_page(&mut snap, &settings.page, 0x9a9e_0002, "规划", "", Some(plan));
    snap.rev = 1;
    let snap = Arc::new(snap);
    // 待确认的提议在库里的聊天消息里，快照里没有：照样张手写四条。
    let waiting: Vec<_> = ["周六去旧书市 → 灵感", "雨后的梧桐 + 梧桐叶的颜色", "债务与风险 — 土地财政是发动机", "可供性与意图 → 课程"].into_iter().enumerate().map(|(i, label)| kb_domain::view::Pending { message: Id(7), index: i, label: label.into() }).collect();
    let given = kb_domain::view::Given { waiting: waiting.into(), ..Default::default() };
    let mut feeds = crate::views::run(&snap, &settings, day, &given, &Default::default());
    crate::shots::pin_clock(feeds.values_mut());
    // 表格组件（design/views.md「表格组件」）：一张只有手填表的页面，格子里数字、日期、是非各按值认。
    let sheet = r#"{ "kind": "sheet", "at": [0, 0], "size": [15, 8], "data": { "title": "采购", "cols": [{ "key": "a", "label": "名称" }, { "key": "b", "label": "数量" }, { "key": "c", "label": "日期" }, { "key": "d", "label": "买了" }], "rows": [{ "key": "r1", "cells": { "a": "稿纸", "b": "12", "c": "2026-11-30", "d": "true" } }, { "key": "r2", "cells": { "a": "墨水", "b": "3", "c": "2026-12-02", "d": "false" } }, { "key": "r3" }] } }"#;
    // 只有这一块的页面，id 比主页小：`page_from("home")` 取最小的，所以它顶替主页出现在导航的"主页"上。
    let mut with_sheet = (*snap).clone();
    add_page(&mut with_sheet, &settings.page, 0x9a9e_0000, "表格", "home", Some(sheet));
    let with_sheet = Arc::new(with_sheet);
    World { snap, with_sheet, feeds, settings }
}

/// 基准：主页的各块来回滚 `PAN_FRAMES` 帧，每帧交一份清单。
pub(crate) fn pan(theme: &Theme, size: (u32, u32, f64), sink: &mut dyn FnMut(kb_scene::DrawList)) {
    let w = world();
    let mut sh = Shot::new(theme, &w.snap, &w.feeds, &w.settings.page, DAY, size);
    for k in 0..crate::shots::PAN_FRAMES {
        sink(sh.step(crate::shots::pan_wheel(size, k)));
    }
}

/// 四块靠原料或日期的面板摆成一页（顶替主页）。filled：假白板上添一年里零散建的卡（热力图数它们的建卡日），
/// 三张卡当读过的书，再给一份卡包到期数；不 filled 是什么都还没有的样子（连卡也没有）。
fn panels_world(base: &World, filled: bool) -> (Arc<Snapshot>, Material, Feeds) {
    let mut snap = if filled { (*base.snap).clone() } else { Snapshot::default() };
    let mut material = Material::default();
    if filled {
        let mut books: Vec<Id> = snap.nodes.keys().copied().collect();
        books.sort();
        books.truncate(3);
        for (id, title) in books.iter().zip(["设计心理学", "乡土中国", "置身事内"]) {
            snap.nodes.get_mut(id).expect("刚取的卡").title = title.into();
        }
        material.set_reading(books.into_iter().zip([42, 7, 183]).collect());
        let deck = |n: u128, title: &str, color: &str, due: u64| serde_json::json!({ "id": Id(n).to_string(), "title": title, "color": color, "due": due, "total": 30 });
        material.set_decks(Decks::read(&serde_json::json!({
            "decks": [deck(0xdec1, "认知心理学", "sun", 12), deck(0xdec2, "日语单词", "sage", 5), deck(0xdec3, "经济学原理", "sky", 3), deck(0xdec4, "今天没有到期", "coral", 0)],
            "inbox": { "color": "coral", "due": 2, "total": 4 },
            "due_total": 22,
        })));
        // 建卡时间在 ULID 高 48 位：每个有记录的那天放几张空白卡的拷贝。
        let spare = snap.nodes.values().next().expect("假白板有卡").clone();
        let day = chrono::NaiveDate::parse_from_str(DAY, "%Y-%m-%d").expect("截图的日期");
        let noon = day.and_hms_opt(12, 0, 0).expect("正午").and_utc().timestamp_millis() as u128;
        for back in 0..260u128 {
            for n in 0..(back * 37 % 11).saturating_sub(4) {
                let id = Id(((noon - back * 86_400_000) << 80) | (n + 1));
                let mut node = spare.clone();
                (node.id, node.title) = (id, "记录".into());
                snap.nodes.insert(id, node);
            }
        }
    }
    let region = Id(0x9a9e_0000);
    add_page(&mut snap, &base.settings.page, region.0, "主页", "home", Some(r#"{ "kind": "view", "at": [0, 0], "size": [24, 7], "data": { "title": "热力图", "show": "heatmap" } }"#));
    for (i, (name, at)) in [("闪卡待复习", [0.0, 7.0]), ("最近在读", [15.0, 7.0])].into_iter().enumerate() {
        let preset = page_template::presets().iter().find(|p| p.name == name).expect("清单里有这一种");
        let mut c = page_template::component(&preset.block, at, region, &base.settings.page).expect("清单里的块");
        c.id = Id(region.0 * 16 + 1 + i as u128);
        snap.components.insert(c.id, c);
    }
    snap.rev = 1;
    let snap = Arc::new(snap);
    let feeds = crate::views::run(&snap, &base.settings, DAY, &material.given(&snap, Default::default()), &Default::default());
    (snap, material, feeds)
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let base = world();
    let (snap, with_sheet, feeds, settings) = (&base.snap, &base.with_sheet, &base.feeds, &base.settings);
    let day = DAY;
    let mut s = Shooter::new(&snap, c.dir);
    for size in SIZES {
        let tag = crate::shots::tag(size);
        // 每个场景一份新的页面状态：截图没有命令线程，上一场松手留下的落点预览不带进下一场。
        let new = || Shot::new(&theme, &snap, &feeds, &settings.page, &day, size);
        let mut sh = new();
        sh.shoot(&mut s, &format!("{tag}-home"), Input::default());
        let (first, second) = (sh.block(0), sh.block(1));
        let at = |r: [f32; 4], fx: f32, fy: f32| [r[0] + (r[2] - r[0]) * fx, r[1] + (r[3] - r[1]) * fy];
        sh.shoot(&mut s, &format!("{tag}-hover"), hover(at(first, 0.5, 0.15)));
        // 拖第一块往右下，压到第二块：第二块被往下推，第一块跟着手、落点垫淡底。
        new().drag(&mut s, &format!("{tag}-drag"), at(first, 0.5, 0.15), at(second, 0.45, 0.55));
        // 拉第一块的右下角往右往下：压到右边那块，把它往下推。
        let mut sh = new();
        let g = sh.grip(0);
        sh.drag(&mut s, &format!("{tag}-resize"), g, [g[0] + (second[2] - second[0]) * 0.6, g[1] + (first[3] - first[1]) * 0.3]);
        Shot::new(&theme, &with_sheet, &feeds, &settings.page, &day, size).shoot(&mut s, &format!("{tag}-sheet"), Input::default());
        // 靠原料和日期的几块：有数据、什么都没有各一页；弹窗里各指一种看预览；再从块菜单进“切换内容”。
        for filled in [true, false] {
            let (snap, material, feeds) = panels_world(&base, filled);
            let state = if filled { "data" } else { "empty" };
            let panels = || {
                let mut sh = Shot::new(&theme, &snap, &feeds, &base.settings.page, day, size);
                sh.pages.material = material.clone();
                sh.step(Input::default());
                sh
            };
            panels().shoot(&mut s, &format!("{tag}-panels-{state}"), Input::default());
            let mut sh = panels();
            sh.click_add();
            for (i, p) in page_template::presets().iter().enumerate() {
                sh.pick_kind(i);
                sh.shoot(&mut s, &format!("{tag}-{state}-add-{i}-{}", p.name), Input::default());
            }
            let mut sh = panels();
            sh.open_menu(1);
            sh.shoot(&mut s, &format!("{tag}-{state}-block-menu"), Input::default());
            sh.click_switch();
            sh.shoot(&mut s, &format!("{tag}-{state}-switch"), Input::default());
            // 从“闪卡待复习”换指到“最近在读”：确认钮亮起来。
            sh.pick_kind(page_template::presets().len() - 1);
            sh.shoot(&mut s, &format!("{tag}-{state}-switch-picked"), Input::default());
        }
        let mut sh = new();
        sh.open_plan();
        sh.shoot(&mut s, &format!("{tag}-plan"), Input::default());
        // 块的 ⋯ 菜单：指着第一块、点右上的 ⋯。
        let mut sh = new();
        sh.open_menu(0);
        sh.shoot(&mut s, &format!("{tag}-block-menu"), Input::default());
        // 改名：去规划页、点页名（截图没有 egui，字是 kb-ui 铺的）。
        let mut sh = new();
        sh.open_plan();
        sh.click_title();
        sh.shoot(&mut s, &format!("{tag}-rename"), Input::default());
    }
}

fn hover(p: [f32; 2]) -> Input {
    Input { pointer: Some(p), ..Input::default() }
}

/// 照模板（template 非空）或一块（block 的 JSON）在快照里建一张页面：和 update_page 同一个换算函数。
pub(crate) fn add_page(snap: &mut Snapshot, cfg: &kb_command::PageSettings, n: u128, name: &str, template: &str, block: Option<&str>) {
    let region = Id(n);
    snap.regions.insert(region, Region { id: region, name: name.into(), bounds: [0.0, 0.0, cfg.width, cfg.width], style: None, page: Some(template.into()) });
    let blocks: Vec<page_template::Block> = match block {
        Some(b) => vec![serde_json::from_str(b).expect("截图的块")],
        None => page_template::template(template).expect("模板").blocks,
    };
    for (i, b) in blocks.iter().enumerate() {
        let mut c = page_template::component(b, b.at.unwrap_or([0.0, 0.0]), region, cfg).expect("模板里的块");
        c.id = Id(n * 16 + i as u128);
        snap.components.insert(c.id, c);
    }
}

struct Shot<'a> {
    theme: &'a Theme,
    snap: &'a Arc<Snapshot>,
    feeds: &'a Feeds,
    comps: crate::comps::Parsed,
    cfg: &'a kb_command::PageSettings,
    day: &'a str,
    size: (u32, u32, f64),
    cover: Rig,
    pages: UserPages,
    now: f64,
}

impl<'a> Shot<'a> {
    fn new(theme: &'a Theme, snap: &'a Arc<Snapshot>, feeds: &'a Feeds, cfg: &'a kb_command::PageSettings, day: &'a str, size: (u32, u32, f64)) -> Self {
        let mut nav = Nav::new();
        nav.mark(Opens::Home);
        let mut pages = UserPages::default();
        pages.show_home();
        let mut sh = Shot { theme, snap, feeds, comps: crate::comps::parse(snap), cfg, day, size, cover: Rig::new(nav, ChatPane::default()), pages, now: 0.0 };
        // 先画一帧：块的矩形、命中表有了，后面才指得准。
        sh.step(Input::default());
        sh
    }

    /// 第 i 块（按画的顺序）在屏幕上的矩形。
    fn block(&self, i: usize) -> [f32; 4] {
        self.pages.blocks()[i].1
    }

    /// 第 i 块右下角改大小的角标中心。
    fn grip(&self, i: usize) -> [f32; 2] {
        let g = crate::user_page::grip_rect(self.theme, self.block(i), self.size.2 as f32);
        [(g[0] + g[2]) / 2.0, (g[1] + g[3]) / 2.0]
    }

    fn step(&mut self, input: Input) -> kb_scene::DrawList {
        let f = PageIn { feeds: self.feeds, comps: &self.comps, cfg: self.cfg, today: self.day, now: self.now, ..crate::shots::page_in(self.theme, self.snap, &input, self.size) };
        let pages = &mut self.pages;
        let (out, _) = self.cover.frame(&f, false, |ui| pages.frame(ui, &f));
        self.pages.handle(&out.events, &f);
        self.pages.take();
        self.now += 1.0 / 60.0;
        out.list
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str, input: Input) {
        // 命中表用上一帧的：同一个指针先画两帧，悬停才认得出。
        self.step(Input { pressed: false, released: false, ..input.clone() });
        let list = self.step(input);
        s.save(name, &list, [self.size.0, self.size.1]);
    }

    /// 按住 from、拖到 to（停在半路不松手）存一张，再松手（截图没有命令线程，松手只清掉拖动）。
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

    /// 点页底的"加一块"。
    fn click_add(&mut self) {
        let r = self.pages.row_button("add").expect("页底有加一块");
        self.click([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]);
    }

    /// 弹窗里指第 i 种，等后台的预览出来。
    fn pick_kind(&mut self, i: usize) {
        let r = self.pages.picker_item(i).expect("弹窗开着");
        self.click([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]);
        for _ in 0..200 {
            self.step(Input::default());
            if !self.pages.picker_pending() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// 点页底"我的页面"里的第一张（规划）。
    fn open_plan(&mut self) {
        let r = self.pages.row_button("page").expect("页底有规划");
        self.click([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]);
    }

    /// 块菜单开着时点第一项“切换内容”（纸上两行：它和“拿掉”）。
    fn click_switch(&mut self) {
        let r = self.pages.menu_paper().expect("块菜单开着");
        self.click([(r[0] + r[2]) / 2.0, r[1] + (r[3] - r[1]) * 0.28]);
        // 菜单淡出、弹窗淡入走完再拍。
        for _ in 0..30 {
            self.step(Input::default());
        }
    }

    /// 指着第 i 块、点它右上的 ⋯。
    fn open_menu(&mut self, i: usize) {
        let r = self.block(i);
        self.step(hover([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]));
        self.step(hover([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]));
        let b = crate::user_page::corner_button(self.theme, r, self.size.2 as f32);
        self.click([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
    }

    /// 点页名。
    fn click_title(&mut self) {
        let r = self.pages.title_rect().expect("非主页有页名");
        self.click([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]);
    }

    fn click(&mut self, p: [f32; 2]) {
        self.step(hover(p));
        self.step(hover(p));
        self.step(Input { pointer: Some(p), down: true, pressed: true, ..Input::default() });
        self.step(Input { pointer: Some(p), released: true, ..Input::default() });
        self.step(Input::default());
    }
}
