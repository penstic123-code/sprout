//! 收集盒页（restyle-v3.md 1.14 同法，ui-redesign.md「收集盒规矩」）：盖住白板露出来的那块（和闪卡页一样在白板页面里，聊天面板留着）。
//! 样子是图书馆的卡片目录柜：顶行名字 + 张数 + 时间 / 主题切换；昨晚整理一行（点开逐张、每张能撤回）；柜子里一排抽屉面，
//! 点面换开的那格；拉开那格里是分段的卡列：时间视图一条竖时间线、一段一个节点，点段名折起 / 展开（主题视图整格一段，
//! 点头一行）；折着的段不排卡也不画。去处色签点一下照建议放过去（卡朝右上飞走）。整页可竖滚。
//! 数据只经命令拿（`inbox`、`last_organize`，ops.rs 的 Read；照办和撤回是 Act），快照换了版本才重取；页没开时只数待整理几张
//! （`query` 的 total），聊天面板的黄点按它亮。
//! 摆放在 place.rs（唯一的函数），一张卡的版面和画法在 card.rs，读回答和分抽屉在 data.rs。

pub mod card;
mod data;
mod place;

use kb_ui::geom::contains;
use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
};

use kb_domain::Id;
use kb_motion::Motion;
use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Event, Flags, Icon, Ui};
use serde_json::{Value, json};

pub use data::{Board, Dest, Entry, Group, Inbox, Item, Last, Placed};
use data::{Drawer, Fold};

use crate::{image_pick::Pick, layers::COVER, measure::Measure, paint, ops::Request, overlays::{Effect, Overlay, PageIn}, page::Opens, page_view::Origin, progress_row, transfer::{Kind, Phase}};

/// 收集盒页里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("inbox").part(name)
}

#[derive(Default)]
pub struct InboxPage {
    /// 开着（导航点了"收集盒"）。
    pub open: bool,
    /// 白板托盘开着（tray.rs）：页没开也要整份数据，快照换版本照样重取。
    pub tray: bool,
    pub data: Inbox,
    /// 还在讲的演示板（框实例，`running`）：列表里先不出。
    running: Option<Id>,
    pub last: Last,
    pub group: Group,
    /// 拉开的是第几格（同时只开一格，默认第一格）。
    pub drawer: usize,
    /// 昨晚整理展开了。
    pub last_open: bool,
    /// 点过的段开着没有（没点过的：每格最新那段开着，其余折着）。时间线的段关页就忘，主题格的记到退出（设置里没有页面状态可借）。
    folds: HashMap<Fold, bool>,
    /// 每段卡区高度 1 ↔ 0（折起 / 展开的过渡）。
    fold: Motion<f32>,
    /// 待整理几张：页开着时是 `inbox` 的 waiting，没开时是 `query` 的 total。聊天面板的黄点读它。
    pub waiting: usize,
    /// 交给白板页面的：点开的卡、白板（`pick`；托盘点开的也放这里）。
    pub out: Vec<Effect>,
    /// 照建议放过去、正在飞走的卡（数据回来、卡不在了就移掉）。
    flying: HashSet<Id>,
    fly: Motion<f32>,
    /// 抽屉（点击按它认是哪一张）和卡的版面：数据、快照、主题、分组、日期、宽度变了才重算（`refresh`、`frame`），不再每帧排一遍。
    drawers: Vec<Drawer>,
    /// 上一帧抽屉面摆在哪（截图按它停指针）。
    faces: Vec<Rect>,
    stamp: Option<Stamp>,
    /// 和抽屉里的东西一一对应；只排露过面的段，别的是 None。
    layouts: Option<(LayoutKey, Vec<Option<card::Layout>>)>,
    /// 数据换一份（回答到了、截图装上）加一。
    serial: u64,
    measure: Measure,
    asks: Vec<Request>,
    rev: Option<u64>,
    /// "导入"钮开着的选文件框（选完发 `Request::Import`）。
    pick: Pick<Vec<PathBuf>>,
}

/// 抽屉和区域色依赖的东西：同一份戳，派生数据就不重算。
#[derive(Clone, Copy, PartialEq)]
struct Stamp {
    serial: u64,
    rev: u64,
    theme: u64,
    group: Group,
    day: chrono::NaiveDate,
}

/// 拉开那格的卡版面依赖的东西：数据、主题、像素比、开的哪格、列宽（物理像素）。
#[derive(Clone, Copy, PartialEq)]
struct LayoutKey {
    serial: u64,
    theme: u64,
    dpr: u32,
    drawer: usize,
    col: u32,
}

/// 点开一样（收集盒页、托盘共用）：卡沉浸打开；白板关掉这一页、白板跳到它的 first 节点；读书白板打开那本书的阅读页。
pub fn pick(w: &card::What) -> Effect {
    match w {
        card::What::Card(it) => Effect::Open(it.id, Origin::Inbox),
        card::What::Board(b) => Effect::Go(match (b.book, b.frame) {
            (Some(book), _) => Opens::Book(book),
            (None, Some(frame)) => Opens::Demo(frame),
            (None, None) => Opens::Jump(b.first),
        }),
    }
}

/// 抽屉里的一样东西对上回答里的那张卡 / 那块白板。
pub(crate) fn what(data: &Inbox, e: Entry) -> Option<card::What<'_>> {
    Some(match e {
        Entry::Card(n) => card::What::Card(data.items.get(n)?),
        Entry::Board(n) => card::What::Board(data.boards.get(n)?),
    })
}

impl InboxPage {
    pub fn show(&mut self) {
        self.open = true;
        // 下一帧重取整份（页没开时只数过张数）。
        self.rev = None;
    }

    /// 白板托盘开 / 关：开的那一下重取整份。
    pub fn set_tray(&mut self, on: bool) {
        if on && !self.tray {
            self.rev = None;
        }
        self.tray = on;
    }

    /// 快照换了版本：页（或托盘）开着重取卡和昨晚整理，都没开只数待整理几张。白板页面每帧都调（页没开也要给黄点数）。
    /// 这一轮还在讲的演示板（框实例）：讲完才进收集盒（design/ai-demo.md），这期间列表里不出它。变了就重取一次。
    pub fn running(&mut self, frame: Option<Id>) {
        if self.running != frame {
            self.running = frame;
            self.rev = None;
        }
    }

    pub fn sync(&mut self, rev: u64) {
        if self.rev == Some(rev) {
            return;
        }
        self.rev = Some(rev);
        if self.open || self.tray {
            self.asks.push(Request::Read("inbox", json!({ "group": self.group.arg() })));
            self.asks.push(Request::Read("last_organize", json!({})));
        } else {
            self.asks.push(Request::Read("query", json!({ "view": "inbox", "limit": 0 })));
        }
    }

    /// 截图用：直接装上数据（没有知识库时命令发不出去）。
    pub fn fill(&mut self, data: Inbox, last: Last, rev: u64) {
        self.waiting = data.waiting;
        (self.data, self.last, self.rev) = (data, last, Some(rev));
        self.serial += 1;
    }

    /// 数据到了 / 快照、主题、分组、日期变了：区域色和抽屉重算一次（页和托盘都在帧首调；戳没变就什么也不做）。
    /// 数据换了几次（托盘按它认版面过期没有）。
    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }

    pub(crate) fn refresh(&mut self, f: &PageIn) {
        let stamp = Stamp { serial: self.serial, rev: f.snap.rev, theme: f.theme.version, group: self.group, day: data::day(f.unix) };
        if self.stamp == Some(stamp) {
            return;
        }
        let tint = |r: Id| f.theme.region_tint(f.snap.regions.get(&r)?.style.as_deref());
        for it in &mut self.data.items {
            it.tint = it.dest.as_ref().and_then(|d| tint(d.region));
        }
        for p in &mut self.last.placed {
            p.tint = tint(p.region);
        }
        self.drawers = data::drawers(&self.data, self.group, f.unix);
        // 抽屉换了一份，下标可能全挪了。
        self.layouts = None;
        self.stamp = Some(stamp);
    }

    /// 第 i 格第 s 段开着没有。
    fn section_open(&self, i: usize, s: usize) -> bool {
        self.drawers.get(i).and_then(|dr| dr.sections.get(s)).is_some_and(|sec| self.folds.get(&sec.key).copied().unwrap_or(s == 0))
    }

    /// 折起 / 展开第 i 格第 s 段（点段名；截图也用，要先 `refresh` 过，抽屉才有）。
    pub(crate) fn toggle_section(&mut self, i: usize, s: usize) {
        let open = self.section_open(i, s);
        if let Some(sec) = self.drawers.get(i).and_then(|dr| dr.sections.get(s)) {
            self.folds.insert(sec.key.clone(), !open);
        }
    }

    /// 截图用：有几格；第 i 个抽屉面上一帧摆在哪。
    pub(crate) fn drawer_count(&self) -> usize {
        self.drawers.len()
    }

    pub(crate) fn face_at(&self, i: usize) -> Rect {
        self.faces.get(i).copied().unwrap_or_default()
    }

    /// 拉开那格里的第 i 样。
    fn entry(&self, i: usize) -> Option<card::What<'_>> {
        what(&self.data, *self.drawers.get(self.drawer)?.entries.get(i)?)
    }

    /// 照建议放过去的一步（batch 里也用）。
    fn place(item: &Item) -> Option<Value> {
        let to = item.dest.as_ref()?;
        Some(json!({ "node": item.id, "region": to.region, "pos": to.at }))
    }

}

impl Overlay for InboxPage {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        self.open = false;
        self.folds.retain(|k, _| matches!(k, Fold::Topic(_)));
    }

    /// 画一帧；返回还有没有过渡在跑。
    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        let (theme, d) = (f.theme, f.dpr);
        self.refresh(f);
        self.drawer = self.drawer.min(self.drawers.len().saturating_sub(1));
        let page = paint::style(theme, &["inbox"], None);
        let name_w = paint::width(&mut self.measure, theme, "收集盒", &page.title) * d;
        let count = self.waiting.to_string();
        let count_w = paint::width(&mut self.measure, theme, &count, &page.minor) * d;
        let n = place::Counts { name_w, count_w, last: !self.last.placed.is_empty(), last_rows: if self.last_open { self.last.placed.len() } else { 0 }, drawers: self.drawers.len(), progress: *f.import != Phase::Idle, sections: Vec::new() };
        let (open, group, last_open) = (self.drawer, self.group, self.last_open);
        // 折起 / 展开：按段认轨道，第一次看到直接落在目标上。
        self.fold.reduced = f.reduced;
        let mut sections = Vec::new();
        for s in 0..self.drawers.get(open).map_or(0, |dr| dr.sections.len()) {
            let target = if self.section_open(open, s) { 1.0 } else { 0.0 };
            let sec = &self.drawers[open].sections[s];
            let mut key = DefaultHasher::new();
            sec.key.hash(&mut key);
            let reveal = self.fold.drive(key.finish(), target, theme.transition("inbox_fold"), f.now);
            sections.push(place::SectionIn { titled: sec.title.is_some(), range: sec.range.clone(), reveal });
        }
        let n = place::Counts { sections, ..n };
        let import = f.import;
        let unfolded: Vec<bool> = (0..n.sections.len()).map(|s| self.section_open(open, s)).collect();
        let Self { data, last, drawers, measure, flying, fly: motion, layouts, serial, .. } = self;
        let entries: &[Entry] = drawers.get(open).map_or(&[], |dr| &dr.entries);
        let mut p = place::places(theme, f.area, d, &n, |range, cw| {
            // 只给露着的段排版（place.rs 只问它们：几千张卡折着时不白排）；排过的缓存着。
            let key = LayoutKey { serial: *serial, theme: theme.version, dpr: d.to_bits(), drawer: open, col: cw.to_bits() };
            if layouts.as_ref().is_none_or(|(k, _)| *k != key) {
                *layouts = Some((key, entries.iter().map(|_| None).collect()));
            }
            let Some((_, cache)) = layouts else { return Vec::new() };
            range
                .map(|k| {
                    if cache[k].is_none() {
                        cache[k] = what(data, entries[k]).map(|w| card::layout(theme, measure, &w, cw, d, false));
                    }
                    cache[k].as_ref().map_or(0.0, card::Layout::height)
                })
                .collect()
        });
        let layouts = layouts.as_ref().map_or(&[][..], |(_, l)| l.as_slice());
        let over = f.pointer.filter(|q| ui.top(*q) == COVER);
        let fly = theme.transition("inbox_fly");
        ui.scroll(id("scroll"), p.page, p.content, |ui, top| {
            p.shift(top);
            let mut out = Vec::new();
            // 顶行。
            ui.icon_button_as(id("back"), p.back, Icon::ChevronLeft, "icon_button", Flags::default());
            let mid = |r: Rect, t: &kb_theme::TextStyle| [r[0], (r[1] + r[3] - t.line(d)) / 2.0];
            paint::text(&mut out, theme, mid(p.name, &page.title), p.name[2] - p.name[0] + d, "收集盒", &page.title, d, Align::Start);
            paint::text(&mut out, theme, mid(p.count, &page.minor), p.count[2] - p.count[0] + d, &count, &page.minor, d, Align::Start);
            ui.prims(std::mem::take(&mut out));
            ui.segmented(id("group"), p.switch, &["时间", "主题"], if group == Group::Topics { 1 } else { 0 });
            ui.button_as(id("import"), p.import, Some(Icon::Plus), "导入", "button", Flags { selected: false, disabled: import.running() });
            if p.progress != [0.0; 4] {
                progress_row::frame(ui, p.progress, &progress_row::In { theme, d, phase: import, verb: "导入", stop: id("import-stop"), right: false });
            }
            // 昨晚整理。
            if p.last != [0.0; 4] {
                draw_last(ui, theme, measure, f, last, &p, last_open);
            }
            // 柜子。
            let cab = paint::style(theme, &["inbox_cab"], None);
            paint::sheet(&mut out, p.cab, &cab, d);
            ui.prims(std::mem::take(&mut out));
            for (i, (dr, r)) in drawers.iter().zip(&p.faces).enumerate() {
                let face = ui.hit(id("face").child(i), *r, "inbox_face", Flags { selected: i == open, disabled: false }, Cursor::Hand);
                let pull = match (i == open, over.is_some_and(|q| contains(*r, q))) {
                    (true, _) => &["inbox_pull", "inbox_pull_selected"][..],
                    (false, true) => &["inbox_pull", "inbox_pull_hover"],
                    (false, false) => &["inbox_pull"],
                };
                draw_face(&mut out, theme, dr, *r, &face, pull, d);
            }
            if let Some(dr) = drawers.get(open) {
                out.push(Prim::Line { points: vec![[p.cab[0] + cab.padding * d, p.sep], [p.cab[2] - cab.padding * d, p.sep]], color: cab.sep.color.0, width: cab.sep.width * d });
                let head = paint::style(theme, &["inbox_drawer"], None);
                // 主题格整格一段：头一行整行点一下折起 / 展开（先摆钮、后画字：悬停的浅底垫在字下面）。右边有"都照建议放好"时
                // 让出它那一截：两颗钮叠着时先摆的接走按下，整行盖过去那颗就永远点不到。时间线的格在段名上折，头一行点不了。
                let row = [p.head[0], p.head[1], if dr.suggest { p.all[0] } else { p.head[2] }, p.head[3]];
                ui.prims(std::mem::take(&mut out));
                let hy = |t: &kb_theme::TextStyle| (p.head[1] + p.head[3] - t.line(d)) / 2.0;
                let mut tx = p.head[0];
                if dr.sections.first().is_some_and(|s| s.title.is_none()) {
                    ui.button_as(id("fold"), row, None, "", "hit_row", Flags::default());
                    // 箭头在最左（和昨晚整理同一副箭头：开着朝上、折着朝下）。
                    let side = paint::style(theme, &["inbox_undo"], None).size[0] * d;
                    let chev = if unfolded.first() == Some(&true) { Icon::ChevronUp } else { Icon::ChevronDown };
                    ui.icon([p.head[0], (p.head[1] + p.head[3] - side) / 2.0, p.head[0] + side, (p.head[1] + p.head[3] + side) / 2.0], chev, "inbox_undo");
                    tx += side + head.padding * d / 2.0;
                }
                paint::text(&mut out, theme, [tx, hy(&head.title)], p.all[0] - tx, &dr.name, &head.title, d, Align::Start);
                let nw = paint::width(measure, theme, &dr.name, &head.title) * d;
                let info = format!("{} · {} 张", dr.date, dr.entries.len());
                let ix = tx + nw + head.padding * d;
                paint::text(&mut out, theme, [ix, hy(&head.minor)], p.all[0] - ix, &info, &head.minor, d, Align::Start);
                ui.prims(std::mem::take(&mut out));
                if dr.suggest {
                    ui.button_as(id("all"), p.all, Some(Icon::Check), "都照建议放好", "inbox_all", Flags::default());
                }
            }
            ui.prims(std::mem::take(&mut out));
            let sections = drawers.get(open).map_or(&[][..], |dr| &dr.sections);
            if p.line != [0.0; 4] {
                let line = paint::style(theme, &["inbox_line"], None);
                out.push(Prim::Line { points: vec![[p.line[0], p.line[1]], [p.line[0], p.line[3]]], color: line.sep.color.0, width: line.sep.width * d });
                ui.prims(std::mem::take(&mut out));
            }
            // 卡列，一段一段来。
            let fly_to = paint::style(theme, &["inbox_fly"], None);
            for (s, (sec, sp)) in sections.iter().zip(&p.sections).enumerate() {
                if let Some(title) = &sec.title {
                    let head = SectionHead { id: id("section").child(s), name: title, count: sec.range.len(), open: unfolded[s] };
                    draw_section(ui, theme, measure, d, sp, &head);
                }
                // 折起 / 展开途中卡按卡区裁；停稳了才有点按块。
                let settled = sp.reveal >= 1.0;
                let clipped = !settled && !sp.cards.is_empty();
                if clipped {
                    ui.prims([Prim::Layer { clip: sp.body, alpha: 1.0, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] }]);
                }
                // i 是卡在整格里的下标：控件 id 和点击（`entry`）认的都是它。
                for (i, r) in sec.range.clone().zip(&sp.cards) {
                    // 屏外的不画（一千张卡不是每帧都摆上去）。
                    if r[3] < p.page[1] || r[1] > p.page[3] {
                        continue;
                    }
                    let (Some(w), Some(Some(l))) = (entries.get(i).and_then(|e| what(data, *e)), layouts.get(i)) else { continue };
                    // 飞走：0 → 1，走完就不画（数据回来时它本来就不在了）。
                    let k = if flying.contains(&w.id()) { motion.drive_from(w.id().0 as u64, 0.0, 1.0, fly, f.now) } else { 0.0 };
                    if k >= 1.0 {
                        continue;
                    }
                    let l = l.at(*r);
                    let hover = k == 0.0 && over.is_some_and(|q| contains(*r, q));
                    // 色签压在卡上：先摆它，按下才归它。
                    let chip = (l.dest != [0.0; 4] && k == 0.0 && settled).then(|| ui.hit(id("dest").child(i), l.dest, "inbox_dest", Flags::default(), Cursor::Hand).fill.0);
                    if settled {
                        ui.cursor_over(*r, Cursor::Arrow);
                        ui.hit(id("card").child(i), *r, "inbox_card", Flags::default(), Cursor::Arrow);
                    }
                    let region = match w {
                        card::What::Card(it) => it.tint.as_deref(),
                        card::What::Board(_) => None,
                    };
                    if k > 0.0 {
                        // 绕卡中心缩到 scale、再往右上挪 size（kurbo 仿射：x' = s·x + (1 - s)·cx + dx）。
                        let s = 1.0 + (fly_to.scale - 1.0) * k;
                        let c = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
                        let [dx, dy] = fly_to.size.map(|v| v * d * k);
                        out.push(Prim::Layer { clip: p.page, alpha: 1.0 - k, transform: [s, 0.0, 0.0, s, (1.0 - s) * c[0] + dx, (1.0 - s) * c[1] + dy] });
                    }
                    card::draw(&mut out, theme, &w, &card::Paint { l: &l, hover, tint: region, now: f.unix, tray: false, chip }, d);
                    if k > 0.0 {
                        out.push(Prim::Unlayer);
                    }
                    ui.prims(std::mem::take(&mut out));
                }
                if clipped {
                    ui.prims([Prim::Unlayer]);
                }
            }
        });
        // 两张过渡表都要 sweep（不能短路）。
        self.faces = std::mem::take(&mut p.faces);
        let (a, b) = (motion.sweep(), self.fold.sweep());
        a || b
    }

    /// 这一帧的点击：切换分组、昨晚整理展开 / 撤回、换抽屉、照建议放（一张 / 整格）、点开卡或白板。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        let hit = |e: &Event, name: &str, n: usize| (0..n).find(|k| matches!(e, Event::Clicked(i) if *i == id(name).child(*k)));
        let n = self.drawers.get(self.drawer).map_or(0, |dr| dr.entries.len());
        // 色签、撤回压在卡上：同一下点到它们就不算点卡。
        let mut taken = false;
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("back") => {
                    self.out.push(Effect::Go(Opens::Page(crate::page::BOARD)));
                    taken = true;
                }
                Event::Picked(i, k) if i == id("group") => {
                    let g = if k == 1 { Group::Topics } else { Group::Created };
                    if g != self.group {
                        (self.group, self.drawer) = (g, 0);
                        self.asks.push(Request::Read("inbox", json!({ "group": g.arg() })));
                    }
                }
                Event::Clicked(i) if i == id("last") => self.last_open = !self.last_open,
                Event::Clicked(i) if i == id("fold") => self.toggle_section(self.drawer, 0),
                // 选文件框在自己的线程上开（image_pick.rs）；多选，文件夹和 Obsidian 库走拖进来。
                Event::Clicked(i) if i == id("import") => self.pick.start(|d| d.pick_files().unwrap_or_default()),
                // × ：跑着就停（停在当前批之后，已建的卡留下）；出错那一行就点掉（收集盒与书架共用一份状态）。
                Event::Clicked(i) if i == id("import-stop") => {
                    if f.import.running() {
                        self.asks.push(Request::Stop(Kind::Import));
                    } else {
                        self.out.push(Effect::ClearImport);
                    }
                }
                Event::Clicked(i) if i == id("all") => {
                    let items: Vec<Item> = (0..n).filter_map(|k| match self.entry(k)? {
                        card::What::Card(it) if it.dest.is_some() => Some(it.clone()),
                        _ => None,
                    }).collect();
                    let commands: Vec<Value> = items.iter().filter_map(Self::place).map(|a| json!({ "name": "place", "args": a })).collect();
                    if !commands.is_empty() {
                        self.asks.push(Request::Act("batch", json!({ "commands": commands })));
                        self.flying.extend(items.iter().map(|i| i.id));
                    }
                    taken = true;
                }
                _ => {}
            }
            if let Some(s) = hit(e, "section", self.drawers.get(self.drawer).map_or(0, |dr| dr.sections.len())) {
                self.toggle_section(self.drawer, s);
            }
            if let Some(k) = hit(e, "undo", self.last.placed.len()) {
                self.asks.push(Request::Act("undo", json!({ "op": self.last.placed[k].op })));
                taken = true;
            }
            if let Some(k) = hit(e, "face", self.drawers.len()) {
                self.drawer = k;
            }
            if let Some(k) = hit(e, "dest", n) {
                if let Some(card::What::Card(it)) = self.entry(k) {
                    let (id, args) = (it.id, Self::place(it));
                    if let Some(a) = args {
                        self.asks.push(Request::Act("place", a));
                        self.flying.insert(id);
                    }
                }
                taken = true;
            }
        }
        if taken {
            return;
        }
        for e in events {
            if let Some(k) = hit(e, "card", n) {
                let picked = self.entry(k).map(|w| pick(&w));
                self.out.extend(picked);
            }
        }
    }

    /// 这一帧要发给命令线程的请求（关着页也数待整理几张）和点了要去的地方。
    fn take(&mut self) -> Vec<Effect> {
        if let Some(files) = self.pick.take().filter(|f| !f.is_empty()) {
            self.asks.push(Request::Import(files));
        }
        let mut out: Vec<Effect> = self.asks.drain(..).map(Effect::Send).collect();
        out.append(&mut self.out);
        out
    }

    /// 命令线程回来的只读回答。
    fn reply(&mut self, name: &str, v: &Value, _tag: u64) {
        match name {
            "inbox" => {
                self.data = Inbox::read(v);
                let running = self.running;
                self.data.boards.retain(|b| b.frame.is_none() || b.frame != running);
                self.serial += 1;
                self.waiting = self.data.waiting;
                let items = &self.data.items;
                self.flying.retain(|f| items.iter().any(|i| i.id == *f));
            }
            "last_organize" => {
                self.last = Last::read(v);
                self.serial += 1;
            }
            "query" => self.waiting = v["total"].as_u64().unwrap_or(0) as usize,
            _ => {}
        }
    }
}


/// 时间线上一段的段名行要画的东西。
struct SectionHead<'a> {
    id: kb_ui::Id,
    name: &'a str,
    count: usize,
    open: bool,
}

/// 时间线上的一段名：节点在线上（开着的墨色深）；段名 + 张数 + 箭头，整行指着垫浅底、点一下折起 / 展开。
fn draw_section(ui: &mut Ui, theme: &Theme, m: &mut Measure, d: f32, sp: &place::SectionPlace, head: &SectionHead) {
    let st = paint::style(theme, &["inbox_line"], None);
    let node = paint::style(theme, if head.open { &["inbox_node", "inbox_node_selected"] } else { &["inbox_node"] }, None);
    ui.prims([Prim::Fill { rect: sp.node, radius: (sp.node[2] - sp.node[0]) / 2.0, corner: 1.0, color: node.fill.0 }]);
    // 先摆钮、后画字：悬停的浅底垫在字下面。
    ui.button_as(head.id, sp.title, None, "", "hit_row", Flags::default());
    let y = |t: &kb_theme::TextStyle| (sp.title[1] + sp.title[3] - t.line(d)) / 2.0;
    let pad = st.padding * d;
    let mut out = Vec::new();
    let mut x = sp.title[0] + pad;
    x += paint::text_line(&mut out, theme, m, [x, y(&st.title)], sp.title[2] - x, head.name, &st.title, d) + pad;
    x += paint::text_line(&mut out, theme, m, [x, y(&st.minor)], sp.title[2] - x, &format!("{} 张", head.count), &st.minor, d) + pad;
    ui.prims(out);
    let side = st.lift * d;
    let cy = (sp.title[1] + sp.title[3]) / 2.0;
    ui.icon([x, cy - side / 2.0, x + side, cy + side / 2.0], if head.open { Icon::ChevronUp } else { Icon::ChevronDown }, "inbox_undo");
}

/// 一格抽屉面：纸面、中间的标签槽里插一张小卡（名字 + 张数、下一行日期）、下面一道指扣；有今天新卡的标签角上一颗黄点。
/// face：`[ui.inbox_face]` 过渡后的样子（指着浮起、影深一些，拉开着浮得更高）；pull：指扣按哪个状态的部件画
/// （指着深一点，拉开着换成墨色长扣，两种分得开）。
fn draw_face(out: &mut Vec<Prim>, theme: &Theme, dr: &Drawer, r: Rect, face: &kb_theme::NodeStyle, pull: &[&str], d: f32) {
    let r = paint::raised(r, face, d);
    paint::sheet(out, r, face, d);
    let (label, pull, dot) = (paint::style(theme, &["inbox_label"], None), paint::style(theme, pull, None), paint::style(theme, &["inbox_dot"], None));
    let b = face.band * d;
    let lh = label.size[1] * d;
    // 槽：面的左右各留 band，上下按标签高加 band；标签插在槽里，左右再收 label.size[0]。
    let slot = [r[0] + b, r[1] + b, r[2] - b, r[1] + 2.0 * b + lh];
    out.push(Prim::Fill { rect: slot, radius: face.radius * d / 2.0, corner: 1.0, color: face.fill2.0 });
    let li = label.size[0] * d;
    let lab = [slot[0] + li, slot[1] + b / 2.0, slot[2] - li, slot[1] + b / 2.0 + lh];
    out.push(Prim::Fill { rect: lab, radius: label.radius * d, corner: 1.0, color: label.fill.0 });
    paint::outline(out, theme, lab, &label, d);
    // 标签里两行：名字 + 张数（居中），日期。
    let (t1, t2) = (face.title.line(d), face.minor.line(d));
    let top = (lab[1] + lab[3] - t1 - t2) / 2.0;
    let lw = lab[2] - lab[0];
    let title = format!("{}  {}", dr.name, dr.entries.len());
    paint::text(out, theme, [lab[0], top], lw, &title, &face.title, d, Align::Center);
    paint::text(out, theme, [lab[0], top + t1], lw, &dr.date, &face.minor, d, Align::Center);
    // 指扣：标签槽下面居中。
    let [pw, ph] = pull.size.map(|v| v * d);
    let py = (slot[3] + r[3] - ph) / 2.0;
    let cx = (r[0] + r[2]) / 2.0;
    out.push(Prim::Fill { rect: [cx - pw / 2.0, py, cx + pw / 2.0, py + ph], radius: ph / 2.0, corner: 1.0, color: pull.fill.0 });
    if dr.fresh {
        let [dw, dh] = dot.size.map(|v| v * d);
        out.push(Prim::Fill { rect: [lab[2] - dw / 2.0, lab[1] - dh / 2.0, lab[2] + dw / 2.0, lab[1] + dh / 2.0], radius: dw / 2.0, corner: 1.0, color: dot.fill.0 });
    }
}

/// 昨晚整理：一行"昨晚 HH:MM · 放好 n 张 · 每块区域几张（区域实色小签）"，点一下展开逐张（标题、区域签 + 名、撤回钮）。
fn draw_last(ui: &mut Ui, theme: &Theme, m: &mut Measure, f: &PageIn, last: &Last, p: &place::Places, open: bool) {
    use chrono::TimeZone;
    let d = f.dpr;
    let (st, tag) = (paint::style(theme, &["inbox_last"], None), paint::style(theme, &["inbox_tag"], None));
    let mut out = Vec::new();
    if open {
        out.push(Prim::Fill { rect: p.last_block, radius: st.radius * d, corner: st.corner, color: st.fill.0 });
    }
    ui.prims(std::mem::take(&mut out));
    ui.button_as(id("last"), p.last, None, "", "hit_row", Flags::default());
    let pad = st.padding * d;
    let my = |r: Rect, t: &kb_theme::TextStyle| (r[1] + r[3] - t.line(d)) / 2.0;
    // 哪天：今天整理的写"今天"，昨天的写"昨晚"，再早写日期。
    let when = last.at.and_then(|t| chrono::Local.timestamp_opt(t, 0).single());
    let today = chrono::Local.timestamp_opt(f.unix, 0).single().map(|t| t.date_naive());
    let head = when.map_or_else(String::new, |t| {
        let day = match today.map(|n| (n - t.date_naive()).num_days()) {
            Some(0) => "今天".to_string(),
            Some(1) => "昨晚".to_string(),
            _ => t.format("%-m 月 %-d 日").to_string(),
        };
        format!("{day} {} · 放好 {} 张", t.format("%H:%M"), last.placed.len())
    });
    let mut x = p.last[0] + pad;
    let y = my(p.last, &st.minor);
    paint::text(&mut out, theme, [x, y], p.last[2] - x, &head, &st.minor, d, Align::Start);
    x += (paint::width(m, theme, &head, &st.minor) * d) + pad;
    // 每块区域几张（按第一次出现的顺序）。
    let mut regions: Vec<(Id, &str, Option<&str>, usize)> = Vec::new();
    for pl in &last.placed {
        match regions.iter_mut().find(|r| r.0 == pl.region) {
            Some(r) => r.3 += 1,
            None => regions.push((pl.region, &pl.name, pl.tint.as_deref(), 1)),
        }
    }
    let [tw, th] = tag.size.map(|v| v * d);
    let gap = tag.padding * d;
    let chip = |out: &mut Vec<Prim>, tint: Option<&str>, x: f32, cy: f32| {
        let t = paint::style(theme, &["inbox_tag"], tint);
        out.push(Prim::Fill { rect: [x, cy - th / 2.0, x + tw, cy + th / 2.0], radius: th / 2.0, corner: 1.0, color: t.fill.0 });
    };
    let cy = (p.last[1] + p.last[3]) / 2.0;
    for (_, name, tint, n) in &regions {
        chip(&mut out, *tint, x, cy);
        let s = format!("{name} {n}");
        paint::text(&mut out, theme, [x + tw + gap, y], p.last[2] - x, &s, &st.minor, d, Align::Start);
        x += tw + gap + (paint::width(m, theme, &s, &st.minor) * d) + pad;
    }
    ui.prims(std::mem::take(&mut out));
    let side = paint::style(theme, &["inbox_undo"], None).size[0] * d;
    let chev = [p.last[2] - pad - side, cy - side / 2.0, p.last[2] - pad, cy + side / 2.0];
    ui.icon(chev, if open { Icon::ChevronUp } else { Icon::ChevronDown }, "inbox_undo");
    // 清单：每行标题、区域签 + 名、撤回钮；行和行之间一道细线。
    for (i, (pl, r)) in last.placed.iter().zip(&p.last_rows).enumerate() {
        out.push(Prim::Line { points: vec![[r[0], r[1]], [r[2], r[1]]], color: st.sep.color.0, width: st.sep.width * d });
        let undo = [r[2] - side, (r[1] + r[3] - side) / 2.0, r[2], (r[1] + r[3] + side) / 2.0];
        let nw = paint::width(m, theme, &pl.name, &st.minor) * d;
        let nx = undo[0] - pad - nw;
        chip(&mut out, pl.tint.as_deref(), nx - gap - tw, (r[1] + r[3]) / 2.0);
        paint::text(&mut out, theme, [nx, my(*r, &st.minor)], nw + d, &pl.name, &st.minor, d, Align::Start);
        paint::title(&mut out, theme, [r[0], my(*r, &st.title)], nx - gap - tw - pad - r[0], &pl.title, &st.title, d, Align::Start);
        ui.prims(std::mem::take(&mut out));
        ui.icon_button_as(id("undo").child(i), undo, Icon::Reset, "inbox_undo", Flags::default());
    }
}
