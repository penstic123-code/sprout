//! 收集盒页（restyle-v3.md 1.14 同法，ui-redesign.md「收集盒规矩」）：盖住白板露出来的那块（和闪卡页一样在白板页面里，聊天面板留着）。
//! 样子是图书馆的卡片目录柜：顶行名字 + 张数 + 时间 / 主题切换；昨晚整理一行（点开逐张、每张能撤回）。时间视图柜子里一条
//! 竖时间线：一个节点（今年的月 / 往年的年）点名折起 / 展开，开着的节点里一排小抽屉面（周 / 月），点小格看它的卡、再点关上。
//! 主题视图是一排抽屉面，点面换开的那格，点头一行折起 / 展开。折着的节点和小格不排卡也不画。去处色签点一下照建议放过去
//! （卡朝右上飞走）。整页可竖滚。
//! 数据只经命令拿（`inbox`、`last_organize`，ops.rs 的 Read；照办和撤回是 Act），快照换了版本才重取；页没开时只数待整理几张
//! （`query` 的 total），聊天面板的黄点按它亮。
//! 摆放在 place.rs（唯一的函数），一张卡的版面和画法在顶层 card_face.rs，读回答、分组和开合状态在 data.rs。

use crate::card_face as card;
mod data;
mod place;

use kb_ui::geom::contains;
use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    path::PathBuf,
};

use kb_domain::Id;
use kb_motion::Motion;
use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Event, Flags, Icon, Ui};
use serde_json::{Value, json};

pub use data::{Board, Entry, Group, Inbox, Item, Last};
#[cfg(feature = "shots")] // 只有截图要的再导出
pub use data::{Dest, Placed};
use data::{Drawer, Folds, Section};

use crate::{board_picker::{self, BoardPicker, Choice, Mode}, image_pick::Pick, layers::COVER, measure::Measure, paint, ops::Request, overlays::{Effect, Overlay, PageIn}, page::Opens, page_view::Origin, pop_menu::{PopMenu, Row, column}, progress_row, transfer::Phase};

/// 收集盒页里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("inbox").part(name)
}

#[derive(Default)]
pub struct InboxPage {
    /// 卡面样式覆盖的缓存（card_looks.rs），每帧先 sync。
    looks: crate::card_looks::Looks,
    /// 开着（导航点了"收集盒"）。
    pub open: bool,
    /// 白板托盘开着（tray.rs）：页没开也要整份数据，快照换版本照样重取。
    pub tray: bool,
    pub data: Inbox,
    /// 还在讲的演示板（框实例，`running`）：列表里先不出。
    running: Option<Id>,
    pub last: Last,
    pub group: Group,
    /// 主题视图拉开的是第几格（同时只开一格，默认第一格）。
    pub drawer: usize,
    /// 昨晚整理展开了。
    pub last_open: bool,
    /// 哪个节点 / 主题格开着、节点里开着哪个小格。
    folds: Folds,
    /// 节点和小格卡区的高度 1 ↔ 0（折起 / 展开的过渡）。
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
    /// 上一帧抽屉面（时间视图是露着的小格）、节点名摆在哪（截图按它停指针）。
    faces: Vec<Rect>,
    titles: Vec<Rect>,
    /// 上一帧摆了点按块的卡：(第几组, 组里第几样)；点击按它认。
    shown: Vec<(usize, usize, Rect)>,
    stamp: Option<Stamp>,
    /// 按 (第几组, 组里第几样) 记；只有露过面的卡才排。
    layouts: Option<(LayoutKey, HashMap<(usize, usize), card::Layout>)>,
    /// 数据换一份（回答到了、截图装上）加一。
    serial: u64,
    measure: Measure,
    asks: Vec<Request>,
    rev: Option<u64>,
    /// "导入"钮点开的小菜单（选文件 / 选文件夹；系统的选框一次只能选一种）和它开着的选框（选完发 `Request::Scan` 清点）。
    import_menu: Option<PopMenu<Choose, ()>>,
    /// "导入"钮这一帧摆在哪（菜单贴着它出）。
    import_at: Rect,
    pick: Pick<Vec<PathBuf>>,
    /// 卡上右键的小菜单（只有"放到…"，tag 是那张卡）；点了开 `put` 选白板，选完把这张卡摆上去（照建议放的是另一条路，没有建议的卡只能走这条）。
    card_menu: Option<PopMenu<CardAct, Id>>,
    put: Option<BoardPicker>,
    put_node: Option<Id>,
}

/// 卡右键菜单的两项。
#[derive(Clone, Copy)]
enum CardAct {
    Put,
    Delete,
}

#[derive(Clone, Copy)]
enum Choose {
    Files,
    Folders,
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

/// 卡版面依赖的东西：数据、主题、像素比、列宽（物理像素）。
#[derive(Clone, Copy, PartialEq)]
struct LayoutKey {
    serial: u64,
    theme: u64,
    dpr: u32,
    col: u32,
    /// 卡带不带日期（主题视图）：占不占角注行跟它走。
    dated: bool,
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
    /// 点"导入"：钮下面出两项。截图也用。
    pub fn open_import_menu(&mut self) {
        let row = |act, icon, label: &str| Row { act, icon: Some(icon), label: label.into(), selected: false };
        let rows = vec![row(Choose::Files, Icon::Doc, "选文件…"), row(Choose::Folders, Icon::Folder, "选文件夹…")];
        let [_, _, x1, y1] = self.import_at;
        self.import_menu.get_or_insert_with(|| PopMenu::new("inbox_import_menu")).open([x1, y1, x1, y1], column(rows), None, ());
    }

    /// 时间 / 主题分段（页顶行和托盘顶栏画同一条）：当前档跟着 `group`。
    pub(crate) fn group_switch(ui: &mut Ui, id: kb_ui::Id, rect: Rect, group: Group) {
        ui.segmented(id, rect, &["时间", "主题"], usize::from(group == Group::Topics));
    }

    /// 分段选了哪档：换了分组就重取（页和托盘共用一份 `group`，谁点的都一样）。不是这条分段的事件返回 false。
    pub(crate) fn pick_group(&mut self, e: &Event, id: kb_ui::Id) -> bool {
        let Event::Picked(i, k) = *e else { return false };
        if i != id {
            return false;
        }
        let g = if k == 1 { Group::Topics } else { Group::Created };
        if g != self.group {
            (self.group, self.drawer) = (g, 0);
            self.asks.push(Request::Read("inbox", json!({ "group": g.arg() })));
        }
        true
    }

    /// 主题视图下各主题和它的卡（未归类在最前）；时间视图下抽屉是年月节点，不用它。
    pub(crate) fn topics(&self) -> impl Iterator<Item = (&str, &[Entry])> {
        self.drawers.iter().map(|d| (d.name.as_str(), d.entries.as_slice()))
    }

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
    #[cfg(feature = "shots")] // 只有截图用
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
        let tint = |r: Id| crate::region_color::tint(f.theme, f.snap, r);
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

    /// 点节点名 / 主题格头一行：第 i 组折起 / 展开（截图也用，要先 `refresh` 过，分组才有）。
    pub(crate) fn toggle_node(&mut self, i: usize) {
        if let Some(dr) = self.drawers.get(i) {
            self.folds.toggle(dr);
        }
    }

    /// 点第 i 个节点里的第 s 个小格（截图也用）。
    pub(crate) fn pick_box(&mut self, i: usize, s: usize) {
        if let Some(dr) = self.drawers.get(i) {
            self.folds.pick(dr, s);
        }
    }

    /// 截图用：分了几组。
    #[cfg(feature = "shots")] // 只有截图用
    pub(crate) fn drawer_count(&self) -> usize {
        self.drawers.len()
    }

    /// 截图用：上一帧第 k 个抽屉面（时间视图是露着的小格，按画的顺序）/ 第 i 个节点名摆在哪。
    #[cfg(feature = "shots")] // 只有截图用
    pub(crate) fn face_at(&self, k: usize) -> Rect {
        self.faces.get(k).copied().unwrap_or_default()
    }

    /// 截图用：上一帧第一张没有去处的普通文字卡（没有角注行的那种）摆在哪；没有是零矩形。
    #[cfg(feature = "shots")] // 只有截图用
    pub(crate) fn bare_card_at(&self) -> Rect {
        let bare = |g: usize, k: usize| matches!(self.entry(g, k), Some(card::What::Card(it)) if it.dest.is_none() && it.file.is_none() && !matches!(it.kind.as_str(), "audio" | "photo" | "video"));
        self.shown.iter().find(|(g, k, _)| bare(*g, *k)).map_or([0.0; 4], |s| s.2)
    }

    #[cfg(feature = "shots")] // 只有截图用
    pub(crate) fn title_at(&self, i: usize) -> Rect {
        self.titles.get(i).copied().unwrap_or_default()
    }

    /// 第 i 组里的第 k 样。
    fn entry(&self, i: usize, k: usize) -> Option<card::What<'_>> {
        what(&self.data, *self.drawers.get(i)?.entries.get(k)?)
    }

    /// 这一下点的是上一帧哪张卡（name："card" 卡本身，"dest" 它的去处色签）：(第几组, 组里第几样)。
    fn clicked_card(&self, e: &Event, name: &str) -> Option<(usize, usize)> {
        self.shown.iter().copied().find(|(g, k, _)| *e == Event::Clicked(id(name).child(*g).child(*k))).map(|(g, k, _)| (g, k))
    }

    /// 开"放到…"选白板的小弹层；选完把这张卡摆上去。
    fn start_put(&mut self, node: Id) {
        self.put_node = Some(node);
        self.put.insert(BoardPicker::new("inbox_put")).toggle();
    }

    /// 这一下点的是上一帧哪张卡的"放到…"钮：那张卡的 id。
    fn put_clicked(&self, e: &Event) -> Option<Id> {
        let (g, k, _) = self.shown.iter().copied().find(|(g, k, _)| *e == Event::Clicked(id("put").child(*g).child(*k)))?;
        match self.entry(g, k)? {
            card::What::Card(it) => Some(it.id),
            card::What::Board(_) => None,
        }
    }

    /// 第 g 组里带建议的卡整批放过去（折着的小格也算）。
    fn place_all(&mut self, g: usize) {
        let count = self.drawers.get(g).map_or(0, |dr| dr.entries.len());
        let items: Vec<Item> = (0..count)
            .filter_map(|k| match self.entry(g, k)? {
                card::What::Card(it) if it.dest.is_some() => Some(it.clone()),
                _ => None,
            })
            .collect();
        let commands: Vec<Value> = items.iter().filter_map(Self::place).map(|a| json!({ "name": "place", "args": a })).collect();
        if !commands.is_empty() {
            self.asks.push(Request::Act("batch", json!({ "commands": commands })));
            self.out.push(Effect::Notice(format!("已放好 {} 张", items.len())));
            self.flying.extend(items.iter().map(|i| i.id));
        }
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
        self.folds.leave();
        self.import_menu = None;
        self.card_menu = None;
        self.put = None;
    }

    /// Esc：先收选白板的弹层，再收菜单。
    fn back(&mut self) -> bool {
        if self.put.as_ref().is_some_and(BoardPicker::is_open) {
            self.put = None;
            return true;
        }
        self.card_menu.take().is_some_and(|m| m.is_open()) || self.import_menu.take().is_some_and(|m| m.is_open())
    }

    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        if let Some(put) = &mut self.put {
            put.field(ctx, f.theme, f.dpr);
        }
    }

    /// 画一帧；返回还有没有过渡在跑。
    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        let (theme, d) = (f.theme, f.dpr);
        self.looks.sync(f.snap, theme);
        self.refresh(f);
        self.drawer = self.drawer.min(self.drawers.len().saturating_sub(1));
        let page = paint::style(theme, &["inbox"], None);
        let name_w = paint::width(&mut self.measure, theme, crate::page::INBOX, &page.title) * d;
        let count = self.waiting.to_string();
        let count_w = paint::width(&mut self.measure, theme, &count, &page.minor) * d;
        let (open, group, last_open) = (self.drawer, self.group, self.last_open);
        let topics = group == Group::Topics;
        // 折起 / 展开：按节点、小格认轨道，第一次看到直接落在目标上。
        self.fold.reduced = f.reduced;
        let mut nodes = Vec::new();
        let Self { drawers, folds, fold, measure, .. } = self;
        let mut reveal = |key: &data::Fold, target: bool| {
            let mut hash = DefaultHasher::new();
            key.hash(&mut hash);
            fold.drive(hash.finish(), if target { 1.0 } else { 0.0 }, theme.transition("inbox_fold"), f.now)
        };
        // 主题视图只摆拉开的那格；时间线摆每个年节点，开着的年再摆它的月（折着的年里什么都不排不画）。
        let mut year_open = false;
        for (i, dr) in drawers.iter().enumerate().filter(|(i, _)| !topics || *i == open) {
            let on = folds.is_open(dr);
            if !topics && !dr.nested {
                // 年节点只有名字一行，自己下面没有内容：开合就是它的月节点出不出。
                year_open = on;
                nodes.push(place::NodeIn { drawer: i, titled: true, nested: false, all: false, reveal: 0.0, boxes: Vec::new(), cards: None });
                continue;
            }
            if !topics && !year_open {
                continue;
            }
            let shown = reveal(&dr.key, on);
            let (boxes, cards) = if topics {
                (Vec::new(), (shown > 0.0).then(|| place::CardsIn { days: vec![(false, 0..dr.entries.len())], reveal: 1.0 }))
            } else if shown > 0.0 {
                let picked = folds.picked(dr);
                let mut cards = None;
                // 关着的小格也走轨道（停在 0）：点开时才有得过渡。关上是直接收走。
                for (s, sec) in dr.sections.iter().enumerate() {
                    let r = reveal(&sec.key, picked == Some(s));
                    if picked == Some(s) {
                        cards = Some(place::CardsIn { days: day_ranges(sec), reveal: r });
                    }
                }
                (dr.sections.iter().map(|s| box_width(measure, theme, &s.title, d)).collect(), cards)
            } else {
                (Vec::new(), None)
            };
            nodes.push(place::NodeIn { drawer: i, titled: !topics, nested: dr.nested, all: dr.suggest && (topics || on), reveal: shown, boxes, cards });
        }
        let n = place::Counts { name_w, count_w, last: !self.last.placed.is_empty(), last_rows: if self.last_open { self.last.placed.len() } else { 0 }, faces: if topics { self.drawers.iter().map(|dr| box_width(&mut self.measure, theme, &dr.name, d)).collect() } else { Vec::new() }, progress: *f.import != Phase::Idle, nodes };
        let import = f.import;
        let Self { looks, data, last, drawers, folds, measure, flying, fly: motion, layouts, serial, shown, .. } = self;
        shown.clear();
        let mut p = place::places(theme, f.area, d, &n, |i, range, cw| {
            // 只给露着的卡排版（place.rs 只问它们：几千张卡折着时不白排）；排过的缓存着。
            let key = LayoutKey { serial: *serial, theme: theme.version, dpr: d.to_bits(), col: cw.to_bits(), dated: topics };
            if layouts.as_ref().is_none_or(|(k, _)| *k != key) {
                *layouts = Some((key, HashMap::new()));
            }
            let (Some((_, cache)), Some(dr)) = (layouts.as_mut(), drawers.get(i)) else { return Vec::new() };
            range
                .map(|k| {
                    let l = cache.entry((i, k)).or_insert_with(|| what(data, dr.entries[k]).map(|w| card::layout(theme, measure, &w, cw, d, false, topics)).unwrap_or_default());
                    l.height()
                })
                .collect()
        });
        let layouts = layouts.as_ref().map(|(_, l)| l);
        let over = f.pointer.filter(|q| ui.top(*q) == COVER);
        // 这一帧右键点在哪张卡上：(那张卡的 id, 点的位置)。
        let mut context = None;
        let fly = theme.transition("inbox_fly");
        ui.scroll(id("scroll"), p.page, p.content, |ui, top| {
            p.shift(top);
            let mut out = Vec::new();
            // 顶行。
            crate::page_head::back(ui, theme, id("back"), p.back, measure);
            let mid = |r: Rect, t: &kb_theme::TextStyle| [r[0], (r[1] + r[3] - t.line(d)) / 2.0];
            paint::text(&mut out, theme, mid(p.name, &page.title), p.name[2] - p.name[0] + d, crate::page::INBOX, &page.title, d, Align::Start);
            paint::text(&mut out, theme, mid(p.count, &page.minor), p.count[2] - p.count[0] + d, &count, &page.minor, d, Align::Start);
            ui.prims(std::mem::take(&mut out));
            Self::group_switch(ui, id("group"), p.switch, group);
            ui.button_as(id("import"), p.import, Some(Icon::Plus), "导入", "button", Flags { selected: false, disabled: import.busy() });
            if p.progress != [0.0; 4] {
                progress_row::frame(ui, p.progress, &progress_row::In { theme, d, phase: import, verb: "导入", go: id("import-go"), stop: id("import-stop"), right: false });
            }
            // 昨晚整理。
            if p.last != [0.0; 4] {
                draw_last(ui, theme, measure, f, last, &p, last_open);
            }
            // 柜子。
            let cab = paint::style(theme, &["inbox_cab"], None);
            paint::sheet(&mut out, p.cab, &cab, d);
            ui.prims(std::mem::take(&mut out));
            let pointed = |r: Rect| over.is_some_and(|q| contains(r, q));
            for (i, (dr, r)) in drawers.iter().zip(&p.faces).enumerate() {
                let face = ui.hit(id("face").child(i), *r, "inbox_box", Flags { selected: i == open, disabled: false }, Cursor::Hand);
                draw_box(&mut out, theme, &dr.name, dr.fresh, *r, &face, d);
                ui.prims(std::mem::take(&mut out));
            }
            if let (true, Some(dr)) = (p.head != [0.0; 4], drawers.get(open)) {
                out.push(Prim::Line { points: vec![[p.cab[0] + cab.padding * d, p.sep], [p.cab[2] - cab.padding * d, p.sep]], color: cab.sep.color.0, width: cab.sep.width * d });
                let head = paint::style(theme, &["inbox_drawer"], None);
                // 主题格整格一段：头一行整行点一下折起 / 展开（先摆钮、后画字：悬停的浅底垫在字下面）。右边有"都照建议放好"时
                // 让出它那一截：两颗钮叠着时先摆的接走按下，整行盖过去那颗就永远点不到。
                let right = p.nodes.first().map_or([0.0; 4], |n| n.all);
                let end = if right == [0.0; 4] { p.head[2] } else { right[0] };
                ui.prims(std::mem::take(&mut out));
                ui.button_as(id("fold"), [p.head[0], p.head[1], end, p.head[3]], None, "", "hit_row", Flags::default());
                let hy = |t: &kb_theme::TextStyle| (p.head[1] + p.head[3] - t.line(d)) / 2.0;
                // 箭头在最左（和昨晚整理同一副箭头：开着朝上、折着朝下）。
                let side = paint::style(theme, &["inbox_undo"], None).size[0] * d;
                let chev = if folds.is_open(dr) { Icon::ChevronUp } else { Icon::ChevronDown };
                ui.icon([p.head[0], (p.head[1] + p.head[3] - side) / 2.0, p.head[0] + side, (p.head[1] + p.head[3] + side) / 2.0], chev, "inbox_undo");
                let tx = p.head[0] + side + head.padding * d / 2.0;
                paint::text(&mut out, theme, [tx, hy(&head.title)], end - tx, &dr.name, &head.title, d, Align::Start);
                let nw = paint::width(measure, theme, &dr.name, &head.title) * d;
                let info = dr.date.to_string();
                let ix = tx + nw + head.padding * d;
                paint::text(&mut out, theme, [ix, hy(&head.minor)], end - ix, &info, &head.minor, d, Align::Start);
            }
            ui.prims(std::mem::take(&mut out));
            if p.line != [0.0; 4] {
                let line = paint::style(theme, &["inbox_line"], None);
                ui.prims([Prim::Line { points: vec![[p.line[0], p.line[1]], [p.line[0], p.line[3]]], color: line.sep.color.0, width: line.sep.width * d }]);
            }
            // 一组一组来：节点名、小格、开着那格的卡。
            let fly_to = paint::style(theme, &["inbox_fly"], None);
            let day_style = paint::style(theme, &["inbox_day"], None);
            let mut boxes_at = Vec::new();
            for np in &p.nodes {
                let i = np.drawer;
                let Some(dr) = drawers.get(i) else { continue };
                if np.title != [0.0; 4] {
                    draw_node(ui, theme, measure, d, np, dr, folds.is_open(dr));
                }
                if np.all != [0.0; 4] {
                    ui.button_as(id("all").child(i), np.all, Some(Icon::Check), "都照建议放好", "inbox_all", Flags::default());
                }
                // 折起 / 展开途中按露出来的那块裁。
                let clipped = !np.settled && np.body[3] > np.body[1];
                if clipped {
                    ui.prims([Prim::Layer { clip: np.body, alpha: 1.0, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] }]);
                }
                let picked = folds.picked(dr);
                for (s, (sec, r)) in dr.sections.iter().zip(&np.boxes).enumerate() {
                    let on = picked == Some(s);
                    let face = ui.hit(id("box").child(i).child(s), *r, "inbox_box", Flags { selected: on, disabled: false }, Cursor::Hand);
                    draw_box(&mut out, theme, &sec.title, sec.fresh, *r, &face, d);
                    ui.prims(std::mem::take(&mut out));
                    boxes_at.push(*r);
                }
                // 开着那格里按天分的几截，和 place.rs 摆的一一对应。
                let sec = if np.boxes.is_empty() { dr.sections.first() } else { picked.and_then(|s| dr.sections.get(s)) };
                let ranges = sec.map(day_ranges).unwrap_or_default();
                for (di, (dp, (_, range))) in np.days.iter().zip(&ranges).enumerate() {
                    if let (true, Some(day)) = (dp.head != [0.0; 4], sec.and_then(|s| s.days.get(di))) {
                        let t = &day_style.title;
                        paint::text(&mut out, theme, [dp.head[0], (dp.head[1] + dp.head[3] - t.line(d)) / 2.0], dp.head[2] - dp.head[0], &day.title, t, d, Align::Start);
                        ui.prims(std::mem::take(&mut out));
                    }
                    // k 是卡在整组里的下标：控件 id 和点击（`entry`）认的是（第几组, k）。
                    for (k, r) in range.clone().zip(&dp.cards) {
                        // 屏外的不画（一千张卡不是每帧都摆上去）。
                        if r[3] < p.page[1] || r[1] > p.page[3] {
                            continue;
                        }
                        let (Some(w), Some(l)) = (dr.entries.get(k).and_then(|e| what(data, *e)), layouts.and_then(|c| c.get(&(i, k)))) else { continue };
                        // 飞走：0 → 1，走完就不画（数据回来时它本来就不在了）。
                        let flown = if flying.contains(&w.id()) { motion.drive_from(w.id().0 as u64, 0.0, 1.0, fly, f.now) } else { 0.0 };
                        if flown >= 1.0 {
                            continue;
                        }
                        let l = l.at(*r);
                        let hover = flown == 0.0 && pointed(*r);
                        if hover && f.input.context && let (card::What::Card(it), Some(q)) = (&w, over) {
                            context = Some((it.id, q));
                        }
                        // 色签压在卡上：先摆它，按下才归它。
                        let chip = (l.dest != [0.0; 4] && flown == 0.0 && np.settled).then(|| ui.hit(id("dest").child(i).child(k), l.dest, "inbox_dest", Flags::default(), Cursor::Hand).fill.0);
                        // 悬停出"放到…"图标钮（名字悬停才出）：摆在角注行右端，有去处色签就让在它左边；命中先摆它（按下才归它），
                        // 画要等卡画完（不然卡纸盖住它）。
                        let mut put_btn = None;
                        if hover && np.settled && let card::What::Card(_) = w {
                            let side = ui.size("icon_button");
                            // 没有角注行的卡（普通文字卡）：钮坐在右上角、底边贴着内边距的上沿，字从内边距里面起，钮压不到字，悬停也不挪版面。
                            let at = if l.row[3] > l.row[1] {
                                let right = if l.dest == [0.0; 4] { l.row[2] } else { l.dest[0] };
                                let cy = (l.row[1] + l.row[3]) / 2.0;
                                [right - side[0], cy - side[1] / 2.0, right, cy + side[1] / 2.0]
                            } else {
                                [l.row[2] - side[0] + (l.row[1] - l.rect[1]) / 2.0, l.row[1] - side[1], l.row[2] + (l.row[1] - l.rect[1]) / 2.0, l.row[1]]
                            };
                            let put = id("put").child(i).child(k);
                            put_btn = Some((put, at, ui.hit(put, at, "icon_button", Flags::default(), Cursor::Hand)));
                        }
                        if np.settled {
                            ui.cursor_over(*r, Cursor::Arrow);
                            ui.hit(id("card").child(i).child(k), *r, "inbox_card", Flags::default(), Cursor::Arrow);
                            shown.push((i, k, *r));
                        }
                        let region = match w {
                            card::What::Card(it) => it.tint.as_deref(),
                            card::What::Board(_) => None,
                        };
                        if flown > 0.0 {
                            // 绕卡中心缩到 scale、再往右上挪 size（kurbo 仿射：x' = s·x + (1 - s)·cx + dx）。
                            let s = 1.0 + (fly_to.scale - 1.0) * flown;
                            let c = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
                            let [dx, dy] = fly_to.size.map(|v| v * d * flown);
                            out.push(Prim::Layer { clip: p.page, alpha: 1.0 - flown, transform: [s, 0.0, 0.0, s, (1.0 - s) * c[0] + dx, (1.0 - s) * c[1] + dy] });
                        }
                        card::draw(&mut out, theme, &w, &card::Paint { snap: f.snap, looks, l: &l, hover, tint: region, tray: false, dated: topics, chip }, d);
                        if flown > 0.0 {
                            out.push(Prim::Unlayer);
                        }
                        ui.prims(std::mem::take(&mut out));
                        if let Some((put, at, st)) = put_btn {
                            paint::sheet(&mut out, at, &st, d);
                            card::icon_prims(&mut out, theme, Icon::FolderMove, at, st.title.color.alpha(st.title.opacity * st.opacity), d);
                            ui.prims(std::mem::take(&mut out));
                            let tag = ui.size("toolbar_tag")[1];
                            ui.hover_tag(put, at, [(at[0] + at[2]) / 2.0, at[3] + tag], theme.toolbar.tag("put"), "toolbar_tag", measure);
                        }
                    }
                }
                if clipped {
                    ui.prims([Prim::Unlayer]);
                }
            }
            if !topics {
                p.faces = boxes_at;
            }
        });
        if let Some((node, q)) = context {
            let row = |act, icon, label: &str| Row { act, icon: Some(icon), label: label.into(), selected: false };
            let rows = vec![row(CardAct::Put, Icon::FolderMove, "放到…"), row(CardAct::Delete, Icon::Trash, "删除")];
            self.card_menu.get_or_insert_with(|| PopMenu::new("inbox_card_menu")).open([q[0], q[1], q[0], q[1]], column(rows), None, node);
        }
        // 菜单：在纸外面按下就收起。
        self.import_at = p.import;
        if let Some(menu) = &mut self.card_menu {
            if let Some(q) = f.input.pointer.filter(|_| f.input.pressed) {
                menu.eat(q);
            }
            menu.frame(ui, theme, d, f.area);
        }
        let busy = self.put.as_mut().is_some_and(|put| {
            put.frame(ui, theme, d, f.win, f.input.pointer, f.snap, f.space, Mode::Move, &Choice::Book, None, &f.settings.space.default_board);
            put.busy()
        });
        if let Some(menu) = &mut self.import_menu {
            if let Some(q) = f.input.pointer.filter(|_| f.input.pressed) {
                menu.eat(q);
            }
            menu.frame(ui, theme, d, f.area);
        }
        // 两张过渡表都要 sweep（不能短路）。
        self.faces = std::mem::take(&mut p.faces);
        self.titles = p.nodes.iter().map(|n| n.title).collect();
        let (a, b) = (motion.sweep(), self.fold.sweep());
        a || b || busy
    }

    /// 这一帧的点击：切换分组、昨晚整理展开 / 撤回、换抽屉、节点 / 小格开合、照建议放（一张 / 整组）、点开卡或白板。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        let hit = |e: &Event, name: &str, n: usize| (0..n).find(|k| matches!(e, Event::Clicked(i) if *i == id(name).child(*k)));
        // 色签、撤回压在卡上：同一下点到它们就不算点卡。
        let mut taken = false;
        // 选框在自己的线程上开（image_pick.rs），都能多选。
        if let Some((choose, ())) = self.import_menu.as_mut().and_then(|m| m.handle(events)) {
            match choose {
                Choose::Files => self.pick.start(|d| d.pick_files().unwrap_or_default()),
                Choose::Folders => self.pick.start(|d| d.pick_folders().unwrap_or_default()),
            }
        }
        if let Some((act, node)) = self.card_menu.as_mut().and_then(|m| m.handle(events)) {
            match act {
                CardAct::Put => self.start_put(node),
                // 删除不弹确认：直接删，状态条给撤销（Ctrl+Z 同一件事）。
                CardAct::Delete => {
                    self.asks.push(Request::Act("delete", json!({ "nodes": [node] })));
                    self.out.push(Effect::Notice("已删除".into()));
                }
            }
        }
        // 卡上悬停出的"放到…"钮压在卡上：同一下点到它就不算点卡。
        if let Some(node) = events.iter().find_map(|e| self.put_clicked(e)) {
            self.start_put(node);
            taken = true;
        }
        // 选了白板：这张卡摆上去（`Effect::Gather` 一条批量命令 = 一次撤销）。
        if let Some(choice) = self.put.as_mut().and_then(|p| p.handle(events))
            && let Some(node) = self.put_node.take()
            && let Some(to) = board_picker::space_of(f.snap, &f.settings.space.default_board, board_picker::key_of(f.snap, &f.settings.space.default_board, &choice))
        {
            self.out.push(Effect::Gather(HashSet::new(), vec![node], to));
            self.out.push(Effect::Notice("已放好".into()));
        }
        self.out.extend(progress_row::clicks(events, f.import, id("import-go"), id("import-stop")));
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("back") => {
                    self.out.push(Effect::Back);
                    taken = true;
                }
                Event::Picked(..) if self.pick_group(e, id("group")) => {}
                Event::Clicked(i) if i == id("last") => self.last_open = !self.last_open,
                Event::Clicked(i) if i == id("fold") => self.toggle_node(self.drawer),
                Event::Clicked(i) if i == id("import") => self.open_import_menu(),
                _ => {}
            }
            for g in 0..self.drawers.len() {
                if *e == Event::Clicked(id("node").child(g)) {
                    self.toggle_node(g);
                }
                if *e == Event::Clicked(id("all").child(g)) {
                    self.place_all(g);
                    taken = true;
                }
                if let Some(s) = (0..self.drawers[g].sections.len()).find(|s| *e == Event::Clicked(id("box").child(g).child(*s))) {
                    self.pick_box(g, s);
                }
            }
            if let Some(k) = hit(e, "undo", self.last.placed.len()) {
                self.asks.push(Request::Act("undo", json!({ "ops": [self.last.placed[k].op] })));
                taken = true;
            }
            if let Some(k) = hit(e, "face", self.drawers.len()) {
                self.drawer = k;
            }
            if let Some((g, k)) = self.clicked_card(e, "dest") {
                if let Some(card::What::Card(it)) = self.entry(g, k) {
                    let (id, args) = (it.id, Self::place(it));
                    if let Some(a) = args {
                        self.asks.push(Request::Act("place", a));
                        self.out.push(Effect::Notice("已放好".into()));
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
            if let Some((g, k)) = self.clicked_card(e, "card") {
                let picked = self.entry(g, k).map(|w| pick(&w));
                self.out.extend(picked);
            }
        }
    }

    /// 这一帧要发给命令线程的请求（关着页也数待整理几张）和点了要去的地方。
    fn take(&mut self) -> Vec<Effect> {
        if let Some(files) = self.pick.take().filter(|f| !f.is_empty()) {
            self.asks.push(Request::Scan(files));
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

    /// 收集盒里的改动（改名、挪、删）能撤；导入菜单开着时键盘归菜单。
    fn undo(&self) -> bool {
        self.import_menu.is_none()
    }
}


/// 开着那格的卡怎么分截：周格按天（带小标题），别的整截。
fn day_ranges(sec: &Section) -> Vec<(bool, Range<usize>)> {
    if sec.days.is_empty() { vec![(false, sec.range.clone())] } else { sec.days.iter().map(|d| (true, d.range.clone())).collect() }
}

/// 时间线上的一个节点名：圆点在线上（开着的墨色深）；名字 + 箭头（黄点只留在最深一层的抽屉面上，年、月节点不带），整行指着垫浅底、点一下折起 / 展开。
fn draw_node(ui: &mut Ui, theme: &Theme, m: &mut Measure, d: f32, np: &place::NodePlace, dr: &Drawer, open: bool) {
    let st = paint::style(theme, &["inbox_line"], None);
    let node = paint::style(theme, if open { &["inbox_node", "inbox_node_selected"] } else { &["inbox_node"] }, None);
    ui.prims([Prim::Fill { rect: np.dot, radius: (np.dot[2] - np.dot[0]) / 2.0, corner: 1.0, color: node.fill.0 }]);
    // 右边有"都照建议放好"时整行让出它那一截。先摆钮、后画字：悬停的浅底垫在字下面。
    let pad = st.padding * d;
    let end = if np.all == [0.0; 4] { np.title[2] } else { np.all[0] - pad };
    ui.button_as(id("node").child(np.drawer), [np.title[0], np.title[1], end, np.title[3]], None, "", "hit_row", Flags::default());
    let y = |t: &kb_theme::TextStyle| (np.title[1] + np.title[3] - t.line(d)) / 2.0;
    let mut out = Vec::new();
    let mut x = np.title[0] + pad;
    x += paint::text_line(&mut out, theme, m, [x, y(&st.title)], end - x, &dr.name, &st.title, d) + pad;
    let side = st.lift * d;
    let cy = (np.title[1] + np.title[3]) / 2.0;
    let chev = [x, cy - side / 2.0, x + side, cy + side / 2.0];
    ui.prims(out);
    ui.icon(chev, if open { Icon::ChevronUp } else { Icon::ChevronDown }, "inbox_undo");
}

/// 小格的宽：名字量出来加两边内边距，最窄 `[ui.inbox_box]` size[0]（内容定宽，不裁名字）。
fn box_width(m: &mut Measure, theme: &Theme, name: &str, d: f32) -> f32 {
    let b = paint::style(theme, &["inbox_box"], None);
    b.size[0].max(paint::width(m, theme, name, &b.title) + 2.0 * b.padding) * d
}

/// 一格抽屉面（节点里的周小格、主题视图的主题格同一副）：一张小纸、只写名字（周的日期范围 / 主题名），有今天记的角上一颗黄点。开着 / 指着由 face 带来的浮起和字色表达（平放的字浅，浮起的字深），不另画扣。
fn draw_box(out: &mut Vec<Prim>, theme: &Theme, name: &str, fresh: bool, r: Rect, face: &kb_theme::NodeStyle, d: f32) {
    let r = paint::raised(r, face, d);
    paint::sheet(out, r, face, d);
    let t = &face.title;
    paint::text(out, theme, [r[0], (r[1] + r[3] - t.line(d)) / 2.0], r[2] - r[0], name, t, d, Align::Center);
    if fresh {
        let dot = paint::style(theme, &["inbox_dot"], None);
        let [dw, dh] = dot.size.map(|v| v * d);
        let (cx, cy) = (r[2] - face.padding * d, r[1] + face.padding * d);
        out.push(Prim::Fill { rect: [cx - dw / 2.0, cy - dh / 2.0, cx + dw / 2.0, cy + dh / 2.0], radius: dw / 2.0, corner: 1.0, color: dot.fill.0 });
    }
}

/// 昨晚整理：一行"昨晚 HH:MM · 放好 n 张 · 每块区域几张（区域实色小签）"，点一下展开逐张（标题、区域签 + 名、撤回钮）。
fn draw_last(ui: &mut Ui, theme: &Theme, m: &mut Measure, f: &PageIn, last: &Last, p: &place::Places, open: bool) {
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
    // 哪天：今天整理的写"今天"，昨天的写"昨天"，再早写日期。
    let head = last.at.and_then(|t| crate::dates::local(t).map(|l| (t, l))).map_or_else(String::new, |(t, l)| {
        format!("{} {} · 放好 {} 张", crate::dates::day_label(t, f.unix), l.format("%H:%M"), last.placed.len())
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
    let side = paint::style(theme, &["inbox_undo"], None).size[0] * d;
    // 右端那枚展开钮之前放得下几块算几块（窄了不让签压到钮上）。
    let limit = p.last[2] - pad * 2.0 - side;
    for (_, name, tint, n) in &regions {
        let s = format!("{name} {n}");
        let w = tw + gap + paint::width(m, theme, &s, &st.minor) * d;
        if x + w > limit {
            break;
        }
        chip(&mut out, *tint, x, cy);
        paint::text(&mut out, theme, [x + tw + gap, y], w - tw - gap + d, &s, &st.minor, d, Align::Start);
        x += w + pad;
    }
    ui.prims(std::mem::take(&mut out));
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
        ui.icon_button_as(id("undo").child(i), undo, Icon::Back, "inbox_undo", Flags::default());
    }
}
