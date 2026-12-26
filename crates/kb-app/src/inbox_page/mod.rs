//! 收集盒页（restyle-v3.md 1.14 同法，ui-redesign.md「收集盒规矩」）：盖住白板露出来的那块（和闪卡页一样在白板页面里，聊天面板留着）。
//! 样子是图书馆的卡片目录柜：顶行名字 + 张数 + 时间 / 主题切换；昨晚整理一行（点开逐张、每张能撤回）。时间视图柜子里一条
//! 竖时间线：今天 / 本周 / 本月 / 更早四个平铺时段，默认全开，直接排卡，点时段名折起 / 展开。
//! 主题视图是一排抽屉面，点面换开的那格，点头一行折起 / 展开。折着的时段和抽屉不排卡也不画。去处色签点一下照建议放过去
//! （卡朝右上飞走）。整页可竖滚。
//! 数据只经命令拿（`inbox`、`last_organize`，ops.rs 的 Read；照办和撤回是 Act），快照换了版本才重取；页没开时只数待整理几张
//! （`query` 的 total），聊天面板的黄点按它亮。
//! 摆放在 place.rs（唯一的函数），一张卡的摆、点、画在 cards.rs，时段名 / 抽屉面 / 昨晚整理的画法在 view.rs，一张卡的版面和画法在顶层 card_face.rs，读回答、分组和开合状态在 data.rs。

use crate::card_face as card;
mod cards;
mod data;
mod place;
mod view;
pub(crate) use cards::draw_ghost_stack;

use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
};

use kb_domain::Id;
use kb_motion::Motion;
use kb_scene::draw::{Align, Prim, Rect};
use kb_ui::{Cursor, Event, Flags, Icon, Ui};
use serde_json::{Value, json};

pub use data::{Board, Entry, Group, Inbox, Item, Last, day};
#[cfg(feature = "shots")] // 只有截图要的再导出
pub use data::{Dest, Placed};
use data::{Drawer, Folds};

use crate::{board_picker::{self, BoardPicker, Choice, Mode}, image_pick::Pick, layers::COVER, measure::Measure, paint, ops::Request, overlays::{Effect, Overlay, PageIn}, page::Opens, page_doc::Origin, pop_menu::{PopMenu, Row, column}, progress_row, transfer::Phase};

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
    /// 托盘一行的平铺条目和签（和抽屉同一个戳）。
    flat: Vec<(Entry, String)>,
    /// 上一帧抽屉面（时间视图是露着的小格）、节点名摆在哪（截图按它停指针）。
    faces: Vec<Rect>,
    titles: Vec<Rect>,
    /// 上一帧摆了点按块的卡：(第几组, 组里第几样)；点击按它认。
    shown: Vec<(usize, usize, Rect)>,
    stamp: Option<Stamp>,
    /// 按 (第几组, 组里第几样) 记；只有露过面的卡才排。
    layouts: card::Layouts<(usize, usize)>,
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
    /// 卡/白板上右键的小菜单（tag 是那一条 `Entry`）。
    card_menu: Option<PopMenu<CardAct, Entry>>,
    put: Option<BoardPicker>,
    put_nodes: Vec<Id>,
    /// 多选的卡片节点 id。
    selected: HashSet<Id>,
    /// Shift+点击连选的起点卡片 id。
    last_picked: Option<Id>,
    /// 空白处框选矩形（内容滚动坐标：起点, 当前点）。
    marquee: Option<([f32; 2], [f32; 2])>,
    marquee_active: bool,
    /// 按住卡片拖出（进左侧对话或滑出柜子掀开盖层落到活白板）。
    drag_stack: Option<InboxDrag>,
    just_dragged: bool,
    /// 主修饰键（Ctrl/Command）：由 field() 与 intents.rs 同步。
    ctrl: bool,
    /// 推迟到 take() 结算的普通点击（等 field() 同步完本帧 ctrl，防同帧 Ctrl+Click 误打开）。
    pending_click: Option<Entry>,
}

struct InboxDrag {
    at: (usize, usize),
    start: [f32; 2],
    grab: [f32; 2],
    size: [f32; 2],
    dragging: bool,
    edge_since: Option<f64>,
    nodes: Vec<Id>,
}

/// 卡右键菜单（卡：打开 / 闪卡 / 放到… / 删除；白板：打开）。
#[derive(Clone, Copy)]
enum CardAct {
    Open,
    Flashcard(bool),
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
            self.prune_hidden_selection();
            self.asks.push(Request::read("inbox", json!({ "group": g.arg() })));
        }
        true
    }

    /// 托盘用的平铺条目和它们的分组签（`data::flat`，随戳缓存）；要先 `refresh` 过。
    pub(crate) fn flat(&self) -> &[(Entry, String)] {
        &self.flat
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

    /// 这一轮还在讲的演示板（框实例）：讲完才进收集盒（design/ai-demo.md），这期间列表里不出它。变了就重取一次。
    pub fn running(&mut self, frame: Option<Id>) {
        if self.running != frame {
            self.running = frame;
            self.rev = None;
        }
    }

    /// 快照换了版本：页（或托盘）开着重取卡和昨晚整理，都没开只数待整理几张。白板页面每帧都调（页没开也要给黄点数）。
    pub fn sync(&mut self, rev: u64) {
        if self.rev == Some(rev) {
            return;
        }
        self.rev = Some(rev);
        if self.open || self.tray {
            self.asks.push(Request::read("inbox", json!({ "group": self.group.arg() })));
            self.asks.push(Request::read("last_organize", json!({})));
        } else {
            self.asks.push(Request::read("query", json!({ "view": "inbox", "limit": 0 })));
        }
    }

    /// 截图用：直接装上数据（没有知识库时命令发不出去）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn fill(&mut self, data: Inbox, last: Last, rev: u64) {
        self.waiting = data.waiting;
        (self.data, self.last, self.rev) = (data, last, Some(rev));
        self.serial += 1;
    }

    /// 数据换了几次（托盘按它认版面过期没有）。
    pub(crate) fn serial(&self) -> u64 {
        self.serial
    }

    /// 同步主修饰键（Ctrl/Command）状态。
    pub(crate) fn set_ctrl(&mut self, ctrl: bool) {
        self.ctrl = ctrl;
    }

    /// 当前露出来且展开着的抽屉里的所有卡片节点 id（Shift+点击连选顺序）。
    fn visible_card_ids(&self) -> Vec<Id> {
        let topics = self.group == Group::Topics;
        self.drawers
            .iter()
            .enumerate()
            .filter(|(i, dr)| (!topics || *i == self.drawer) && self.folds.is_open(dr))
            .flat_map(|(_, dr)| {
                dr.entries.iter().filter_map(|e| match what(&self.data, *e)? {
                    card::What::Card(it) => Some(it.id),
                    card::What::Board(_) => None,
                })
            })
            .collect()
    }

    /// Shift+点击从 `last_picked` 连选到 `to`。
    fn select_range(&mut self, to: Id) {
        let order = self.visible_card_ids();
        if let Some(anchor) = self.last_picked
            && let (Some(a), Some(b)) = (order.iter().position(|id| *id == anchor), order.iter().position(|id| *id == to))
        {
            let (lo, hi) = (a.min(b), a.max(b));
            self.selected.extend(order[lo..=hi].iter().copied());
        } else {
            self.selected.insert(to);
            self.last_picked = Some(to);
        }
    }

    /// 切换单张卡的选中态，并记录连选起点。
    fn toggle_selected(&mut self, id: Id) {
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
        self.last_picked = Some(id);
    }

    /// 切换分组 / 折起抽屉 / 换主题格后移除不再可见的选中卡片，避免误删或拖走隐藏卡片。
    fn prune_hidden_selection(&mut self) {
        if self.selected.is_empty() && self.last_picked.is_none() {
            return;
        }
        let visible: HashSet<Id> = self.visible_card_ids().into_iter().collect();
        self.selected.retain(|id| visible.contains(id));
        if self.last_picked.is_some_and(|id| !visible.contains(&id)) {
            self.last_picked = None;
        }
    }

    /// 构造整叠拖拽的卡片序列（把按住的那张放最前面，其余当前可见且选中的紧随其后）。
    pub(crate) fn carrying(&self) -> bool {
        self.drag_stack.as_ref().is_some_and(|d| d.dragging)
    }

    pub(crate) fn take_carry(&mut self) -> Vec<Id> {
        let Some(drag) = self.drag_stack.take().filter(|d| d.dragging) else { return Vec::new() };
        self.just_dragged = true;
        self.selected.clear();
        drag.nodes
    }

    fn drag_nodes_for(&self, id: Id) -> Vec<Id> {
        if !self.selected.contains(&id) {
            return vec![id];
        }
        let mut nodes = vec![id];
        for nid in self.visible_card_ids() {
            if nid != id && self.selected.contains(&nid) && !nodes.contains(&nid) {
                nodes.push(nid);
            }
        }
        nodes
    }

    /// 右键菜单动作的作用对象：若右键点在已多选的卡片上，则仅对当前可见的选中卡整批生效。
    fn act_targets(&self, id: Id) -> Vec<Id> {
        if self.selected.contains(&id) && self.selected.len() > 1 {
            let mut out: Vec<Id> = self.visible_card_ids().into_iter().filter(|nid| self.selected.contains(nid)).collect();
            if !out.contains(&id) {
                out.push(id);
            }
            out
        } else {
            vec![id]
        }
    }

    /// 数据到了 / 快照、主题、分组、日期变了：区域色、抽屉和托盘的平铺顺序重算一次（页和托盘都在帧首调；戳没变就什么也不做）。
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
        self.selected.retain(|id| self.data.items.iter().any(|it| it.id == *id));
        if self.last_picked.is_some_and(|id| !self.data.items.iter().any(|it| it.id == id)) {
            self.last_picked = None;
        }
        self.drawers = data::drawers(&self.data, self.group, f.unix);
        self.flat = data::flat(&self.data, self.group, &self.drawers, f.unix);
        self.prune_hidden_selection();
        // 抽屉换了一份，下标可能全挪了。
        self.layouts.clear();
        self.stamp = Some(stamp);
    }

    /// 点节点名 / 主题格头一行：第 i 组折起 / 展开（截图也用，要先 `refresh` 过，分组才有）。
    pub(crate) fn toggle_node(&mut self, i: usize) {
        if let Some(dr) = self.drawers.get(i) {
            self.folds.toggle(dr);
            self.prune_hidden_selection();
        }
    }

    /// 截图用：分了几组。
    #[cfg(feature = "shots")] // 只有截图用
    pub(crate) fn drawer_count(&self) -> usize {
        self.drawers.len()
    }

    /// 截图用：上一帧第 k 个主题抽屉面摆在哪。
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

    /// 开"放到…"选白板的小弹层；选完把这批卡摆上去。
    fn start_put(&mut self, nodes: Vec<Id>) {
        self.put_nodes = nodes;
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
            self.asks.push(Request::act("batch", json!({ "commands": commands })));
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
        self.put_nodes.clear();
        self.selected.clear();
        self.last_picked = None;
        self.marquee = None;
        self.marquee_active = false;
        self.drag_stack = None;
        self.just_dragged = false;
        self.pending_click = None;
    }

    /// Esc：先收选白板的弹层，再收菜单，再清空多选。
    fn back(&mut self) -> bool {
        if self.drag_stack.take().is_some() {
            self.just_dragged = true;
            return true;
        }
        if self.put.as_ref().is_some_and(BoardPicker::is_open) {
            self.put = None;
            self.put_nodes.clear();
            return true;
        }
        if self.card_menu.take().is_some_and(|m| m.is_open()) || self.import_menu.take().is_some_and(|m| m.is_open()) {
            return true;
        }
        if !self.selected.is_empty() {
            self.selected.clear();
            self.last_picked = None;
            return true;
        }
        false
    }

    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        self.ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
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
        // 折起 / 展开：按时段 / 主题格认轨道，第一次看到直接落在目标上。
        self.fold.reduced = f.reduced;
        let mut nodes = Vec::new();
        let Self { drawers, folds, fold, .. } = self;
        let mut reveal = |key: &data::Fold, target: bool| {
            let mut hash = DefaultHasher::new();
            key.hash(&mut hash);
            fold.drive(hash.finish(), if target { 1.0 } else { 0.0 }, theme.transition("inbox_fold"), f.now)
        };
        // 主题视图只摆拉开的那格；时间线平铺各非空时段（今天 / 本周 / 本月 / 更早）。
        for (i, dr) in drawers.iter().enumerate().filter(|(i, _)| !topics || *i == open) {
            let on = folds.is_open(dr);
            let shown = reveal(&dr.key, on);
            let cards = (shown > 0.0).then_some(0..dr.entries.len());
            nodes.push(place::NodeIn { drawer: i, titled: !topics, all: dr.suggest && (topics || on), reveal: shown, cards });
        }
        let n = place::Counts { name_w, count_w, last: !self.last.placed.is_empty(), last_rows: if self.last_open { self.last.placed.len() } else { 0 }, faces: if topics { self.drawers.iter().map(|dr| view::box_width(&mut self.measure, theme, &dr.name, d)).collect() } else { Vec::new() }, progress: *f.import != Phase::Idle, nodes };
        let import = f.import;
        let Self { looks, data, last, drawers, folds, measure, flying, fly: motion, layouts, serial, shown, selected, drag_stack, .. } = self;
        shown.clear();
        let mut p = place::places(theme, f.area, d, &n, |i, range, cw| {
            // 只给露着的卡排版（place.rs 只问它们：几千张卡折着时不白排）；排过的缓存着。
            layouts.fit(card::LayoutKey { serial: *serial, theme: theme.version, dpr: d.to_bits(), col: cw.to_bits(), dated: topics, tray: false });
            let Some(dr) = drawers.get(i) else { return Vec::new() };
            range
                .map(|k| {
                    let l = layouts.get_or((i, k), || what(data, dr.entries[k]).map(|w| card::layout(theme, measure, &w, cw, d, false, topics)).unwrap_or_default());
                    l.height()
                })
                .collect()
        });
        let layouts = &*layouts;
        let over = f.pointer.filter(|q| ui.top(*q) == COVER);
        // 这一帧右键点在哪张卡上：(那张卡的 id, 点的位置)；这一帧刚按在卡身上的卡。
        let mut context = None;
        let mut pressed_card = None;
        let fly_to = paint::style(theme, &["inbox_fly"], None);
        let ghost_alpha = paint::style(theme, &["tray_ghost"], None).opacity;
        let lifted = drag_stack.as_ref().filter(|d| d.dragging).map(|d| d.nodes.as_slice());
        let scroll_top = {
            let cc = cards::Cards { f, data, looks, layouts, flying, selected, lifted, page: p.page, over, topics, fly: theme.transition("inbox_fly"), fly_to: &fly_to, ghost_alpha };
            ui.scroll(id("scroll"), p.page, p.content, |ui, top| {
                p.shift(top);
                let mut out = Vec::new();
                // 顶行。
                crate::page_head::back(ui, theme, id("back"), p.back, measure);
                let mid = |r: Rect, t: &kb_theme::TextStyle| [r[0], paint::mid_y(r, t, d)];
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
                    view::draw_last(ui, theme, measure, f, last, &p, last_open);
                }
                // 柜子。
                let cab = paint::style(theme, &["inbox_cab"], None);
                paint::sheet(&mut out, p.cab, &cab, d);
                ui.prims(std::mem::take(&mut out));
                for (i, (dr, r)) in drawers.iter().zip(&p.faces).enumerate() {
                    let face = ui.hit(id("face").child(i), *r, "inbox_box", Flags { selected: i == open, disabled: false }, Cursor::Hand);
                    view::draw_box(&mut out, theme, &dr.name, dr.fresh, *r, &face, d);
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
                    let hy = |t: &kb_theme::TextStyle| paint::mid_y(p.head, t, d);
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
                // 一组一组来：时段头（时间视图）和它的卡。
                for np in &p.nodes {
                    let i = np.drawer;
                    let Some(dr) = drawers.get(i) else { continue };
                    if np.title != [0.0; 4] {
                        view::draw_node(ui, theme, measure, d, np, dr, folds.is_open(dr));
                    }
                    if np.all != [0.0; 4] {
                        ui.button_as(id("all").child(i), np.all, Some(Icon::Check), "都照建议放好", "inbox_all", Flags::default());
                    }
                    // 折起 / 展开途中按露出来的那块裁。
                    let clipped = !np.settled && np.body[3] > np.body[1];
                    if clipped {
                        ui.prims([Prim::Layer { clip: np.body, alpha: 1.0, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] }]);
                    }
                    // k 是卡在整组里的下标：控件 id 和点击（`entry`）认的是（第几组, k）。
                    for (k, r) in np.cards.iter().enumerate() {
                        cards::draw(&cc, ui, &mut out, motion, measure, shown, &mut context, &mut pressed_card, i, k, dr, np, r);
                    }
                    if clipped {
                        ui.prims([Prim::Unlayer]);
                    }
                }
                top
            })
        };
        let popup_open = self.card_menu.as_ref().is_some_and(|m| m.is_open()) || self.import_menu.as_ref().is_some_and(|m| m.is_open()) || self.put.as_ref().is_some_and(BoardPicker::is_open);
        if f.input.pressed && !popup_open {
            self.just_dragged = false;
            if let Some((i, k, r, cid, pt)) = pressed_card {
                let nodes = self.drag_nodes_for(cid);
                self.drag_stack = Some(InboxDrag { at: (i, k), start: pt, grab: [pt[0] - r[0], pt[1] - r[1]], size: [r[2] - r[0], r[3] - r[1]], dragging: false, edge_since: None, nodes });
            } else if let Some(pt) = over
                && kb_ui::geom::contains(p.page, pt)
            {
                let scroll_edge = paint::style(theme, &["scroll"], None).band * d * 0.5;
                let in_rect = |r: &Rect| *r != [0.0; 4] && kb_ui::geom::contains(*r, pt);
                let on_chrome = in_rect(&p.back)
                    || in_rect(&p.switch)
                    || in_rect(&p.import)
                    || in_rect(&p.progress)
                    || in_rect(&p.last)
                    || in_rect(&p.last_block)
                    || in_rect(&p.head)
                    || p.faces.iter().any(in_rect)
                    || p.nodes.iter().any(|np| in_rect(&np.title) || in_rect(&np.all))
                    || self.shown.iter().any(|(_, _, r)| in_rect(r))
                    || pt[0] >= p.page[2] - scroll_edge;
                if !on_chrome {
                    let content_pt = [pt[0], pt[1] + scroll_top];
                    self.marquee = Some((content_pt, content_pt));
                    self.marquee_active = false;
                }
            }
        }
        if f.input.down {
            if let Some(pt) = f.input.pointer {
                if let Some(drag) = &mut self.drag_stack {
                    if !drag.dragging && crate::press::beyond(drag.start, pt, theme, d) {
                        drag.dragging = true;
                    }
                    if drag.dragging {
                        ui.cursor_hold(Cursor::Grabbing);
                        let cab_pad = paint::style(theme, &["inbox_cab"], None).padding * d;
                        let outside_h = p.cab[0] > f.area[0] + cab_pad * 2.0 && (pt[0] < p.cab[0] - cab_pad || pt[0] > p.cab[2] + cab_pad);
                        // 经过侧边或冲向顶栏不能马上切页。侧边停留才接管，聊天按钮优先。
                        let fab = crate::layers::chat_fab(theme, f.win, d);
                        if outside_h && kb_ui::geom::contains(f.area, pt) && !kb_ui::geom::contains(fab, pt) {
                            let since = *drag.edge_since.get_or_insert(f.now);
                            if f.now - since >= theme.transition("drop_dwell").secs() {
                                let nodes = self.take_carry();
                                self.out.push(Effect::HandOffDrag(nodes));
                            }
                        } else {
                            drag.edge_since = None;
                        }
                    }
                } else if let Some((start, cur)) = &mut self.marquee {
                    let cur_content = [pt[0], pt[1] + scroll_top];
                    *cur = cur_content;
                    if !self.marquee_active && crate::press::beyond(*start, cur_content, theme, d) {
                        self.marquee_active = true;
                    }
                    if self.marquee_active {
                        let start_screen = [start[0], start[1] - scroll_top];
                        let mrect = kb_ui::geom::norm([start_screen[0], start_screen[1], pt[0], pt[1]]);
                        let m = &theme.edit.marquee;
                        let mut mprims = vec![
                            Prim::Clip { rect: p.page, radius: 0.0, corner: 1.0 },
                            Prim::Fill { rect: mrect, radius: 0.0, corner: 1.0, color: theme.edit.marquee_fill.0 },
                        ];
                        kb_scene::pencil::ring(&mut mprims, mrect, 0.0, 1.0, m.color.0, m.width * d);
                        mprims.push(Prim::Unclip);
                        ui.through(|ui| ui.prims(mprims));
                        if !self.ctrl && !f.input.shift {
                            self.selected.clear();
                        }
                        for np in p.nodes.iter().filter(|np| np.settled) {
                            for (k, r) in np.cards.iter().enumerate() {
                                if kb_ui::geom::overlaps(*r, mrect, 0.0)
                                    && let Some(card::What::Card(it)) = self.entry(np.drawer, k)
                                {
                                    self.selected.insert(it.id);
                                }
                            }
                        }
                    }
                }
            }
        }
        if f.input.released {
            if let Some(drag) = self.drag_stack.take()
                && (drag.dragging || f.input.pointer.is_some_and(|p| crate::press::beyond(drag.start, p, theme, d)))
            {
                self.just_dragged = true;
                if let Some(pt) = f.input.pointer {
                    self.out.push(Effect::DropCards(crate::cross_drop::Source::Inbox, drag.nodes, pt));
                }
            }
            if self.marquee.take().is_some() {
                if self.marquee_active {
                    self.marquee_active = false;
                    self.just_dragged = true;
                } else if !self.ctrl && !f.input.shift {
                    self.selected.clear();
                }
            }
        } else if !f.input.down {
            self.drag_stack = None;
            self.marquee = None;
            self.marquee_active = false;
        }
        if let Some(drag) = &self.drag_stack
            && drag.dragging
            && let Some(pt) = f.input.pointer
            && let Some(dr) = self.drawers.get(drag.at.0)
            && let Some(entry) = dr.entries.get(drag.at.1)
            && let Some(w) = what(&self.data, *entry)
            && let Some(l) = self.layouts.get(&drag.at)
        {
            let at = [0.0, 0.0, drag.size[0], drag.size[1]];
            let l = l.at(at);
            cards::draw_ghost_stack(ui, f, &self.looks, &w, &l, at, drag.grab, pt, drag.nodes.len(), false, topics);
        }
        if let Some((entry, q)) = context
            && let Some(w) = what(&self.data, entry)
        {
            let rows = Self::card_menu_rows(f.snap, &w);
            self.card_menu.get_or_insert_with(|| PopMenu::new("inbox_card_menu")).open([q[0], q[1], q[0], q[1]], column(rows), None, entry);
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
        let dragging = self.drag_stack.as_ref().is_some_and(|d| d.dragging);
        let (a, b) = (self.fly.sweep(), self.fold.sweep());
        a || b || busy || dragging || self.marquee_active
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
        if let Some((act, entry)) = self.card_menu.as_mut().and_then(|m| m.handle(events)) {
            self.run_card_act(act, entry);
            taken = true;
        }
        // 卡上悬停出的"放到…"钮压在卡上：同一下点到它就不算点卡。
        if let Some(node) = events.iter().find_map(|e| self.put_clicked(e)) {
            self.start_put(self.act_targets(node));
            taken = true;
        }
        // 选了白板：整批卡片摆上去（`Effect::Gather` 一条批量命令 = 一次撤销）。
        if let Some(choice) = self.put.as_mut().and_then(|p| p.handle(events)) {
            let nodes = std::mem::take(&mut self.put_nodes);
            if !nodes.is_empty()
                && let Some(to) = board_picker::space_of(f.snap, &f.settings.space.default_board, board_picker::key_of(f.snap, &f.settings.space.default_board, &choice))
            {
                let msg = if nodes.len() > 1 { format!("已放好 {} 张", nodes.len()) } else { "已放好".into() };
                self.out.push(Effect::Gather(HashSet::new(), nodes, to));
                self.out.push(Effect::Notice(msg));
                self.selected.clear();
            }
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
            }
            if let Some(k) = hit(e, "undo", self.last.placed.len()) {
                self.asks.push(Request::act("undo", json!({ "ops": [self.last.placed[k].op] })));
                taken = true;
            }
            if let Some(k) = hit(e, "face", self.drawers.len())
                && self.drawer != k
            {
                self.drawer = k;
                self.prune_hidden_selection();
            }
            if let Some((g, k)) = self.clicked_card(e, "dest") {
                if let Some(card::What::Card(it)) = self.entry(g, k) {
                    let (id, args) = (it.id, Self::place(it));
                    if let Some(a) = args {
                        self.asks.push(Request::act("place", a));
                        self.out.push(Effect::Notice("已放好".into()));
                        self.flying.insert(id);
                        self.selected.remove(&id);
                    }
                }
                taken = true;
            }
        }
        if std::mem::take(&mut self.just_dragged) || taken {
            return;
        }
        for e in events {
            if let Some((g, k)) = self.clicked_card(e, "card") {
                match self.entry(g, k) {
                    Some(card::What::Board(b)) => {
                        let eff = pick(&card::What::Board(b));
                        self.selected.clear();
                        self.out.push(eff);
                    }
                    Some(card::What::Card(it)) => {
                        let cid = it.id;
                        if f.input.shift {
                            self.select_range(cid);
                        } else if self.ctrl {
                            self.toggle_selected(cid);
                        } else {
                            self.pending_click = self.drawers.get(g).and_then(|dr| dr.entries.get(k)).copied();
                        }
                    }
                    None => {}
                }
            }
        }
    }

    /// 这一帧要发给命令线程的请求（关着页也数待整理几张）和点了要去的地方。
    fn take(&mut self) -> Vec<Effect> {
        if let Some(entry) = self.pending_click.take()
            && let Some(card::What::Card(it)) = what(&self.data, entry)
        {
            let cid = it.id;
            if self.ctrl {
                self.toggle_selected(cid);
            } else {
                self.selected.clear();
                self.last_picked = Some(cid);
                self.out.push(pick(&card::What::Card(it)));
            }
        }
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

impl InboxPage {
    fn card_menu_rows(snap: &kb_domain::Snapshot, w: &card::What) -> Vec<Row<CardAct>> {
        let row = |act, icon, label: &str| Row { act, icon: Some(icon), label: label.into(), selected: false };
        match w {
            card::What::Card(it) => {
                let is_flash = snap.nodes.get(&it.id).is_some_and(|n| kb_domain::deck::mark(snap, n).is_some());
                let flash = if is_flash { row(CardAct::Flashcard(false), Icon::Cards, "取消闪卡") } else { row(CardAct::Flashcard(true), Icon::Cards, "闪卡") };
                vec![
                    row(CardAct::Open, Icon::Expand, "打开"),
                    flash,
                    row(CardAct::Put, Icon::FolderMove, "放到…"),
                    row(CardAct::Delete, Icon::Trash, "删除"),
                ]
            }
            card::What::Board(_) => vec![row(CardAct::Open, Icon::Board, "打开")],
        }
    }

    fn run_card_act(&mut self, act: CardAct, entry: Entry) {
        let Some(w) = what(&self.data, entry) else { return };
        match (act, w) {
            (CardAct::Open, w) => self.out.push(pick(&w)),
            (CardAct::Flashcard(on), card::What::Card(it)) => {
                let nodes = self.act_targets(it.id);
                let multi = nodes.len() > 1;
                self.asks.push(Request::act("flashcard", json!({ "nodes": nodes, "on": on })));
                if multi {
                    self.selected.clear();
                }
            }
            (CardAct::Put, card::What::Card(it)) => {
                let nodes = self.act_targets(it.id);
                self.start_put(nodes);
            }
            // 删除不弹确认：直接删，状态条给撤销（Ctrl+Z 同一件事）。
            (CardAct::Delete, card::What::Card(it)) => {
                let nodes = self.act_targets(it.id);
                let n = nodes.len();
                self.asks.push(Request::act("delete", json!({ "nodes": nodes })));
                self.out.push(Effect::Notice(if n > 1 { format!("已删除 {n} 张") } else { "已删除".into() }));
                if n > 1 {
                    self.selected.clear();
                } else {
                    self.selected.remove(&it.id);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::{Node, Snapshot, Status, deck};

    use super::*;

    #[test]
    fn card_and_board_context_menus_follow_harmonized_actions() {
        let mut snap = Snapshot::default();
        snap.nodes.insert(Id(1), Node { id: Id(1), kind: "note".into(), status: Status::Confirmed, title: "未标闪卡".into(), body: String::new(), aliases: Vec::new() });
        snap.nodes.insert(Id(2), Node { id: Id(2), kind: "note".into(), status: Status::Confirmed, title: "已标闪卡".into(), body: String::new(), aliases: Vec::new() });
        snap.props.insert(Id(2), vec![(deck::MARK.into(), deck::Mark::Card.raw())]);

        let item = |id: u128| Item { id: Id(id), title: String::new(), kind: "note".into(), ts: 0, text: String::new(), file: None, dest: None, tint: None };
        let it1 = item(1);
        let it2 = item(2);
        let brd = Board { region: Id(9), name: "读书".into(), count: 2, first: Id(3), ts: 0, book: None, frame: None };

        let labels = |w: &card::What| InboxPage::card_menu_rows(&snap, w).into_iter().map(|r| r.label).collect::<Vec<_>>();
        assert_eq!(labels(&card::What::Card(&it1)), vec!["打开", "闪卡", "放到…", "删除"]);
        assert_eq!(labels(&card::What::Card(&it2)), vec!["打开", "取消闪卡", "放到…", "删除"]);
        assert_eq!(labels(&card::What::Board(&brd)), vec!["打开"]);

        let mut page = InboxPage::default();
        page.data.items = vec![it1];
        page.data.boards = vec![brd];
        page.run_card_act(CardAct::Open, Entry::Card(0));
        page.run_card_act(CardAct::Open, Entry::Board(0));
        page.run_card_act(CardAct::Flashcard(true), Entry::Card(0));
        page.run_card_act(CardAct::Delete, Entry::Card(0));
        let effs = page.take();
        assert!(matches!(effs[0], Effect::Send(_)));
        assert!(matches!(effs[1], Effect::Send(_)));
        assert!(matches!(effs[2], Effect::Open(Id(1), Origin::Inbox)));
        assert!(matches!(effs[3], Effect::Go(Opens::Jump(Id(3)))));
        assert!(matches!(effs[4], Effect::Notice(_)));
    }

    #[test]
    fn multi_select_and_batch_context_menu_operate_atomically() {
        let item = |id: u128, ts: i64| Item { id: Id(id), title: format!("卡 {id}"), kind: "note".into(), ts, text: String::new(), file: None, dest: None, tint: None };
        let mut page = InboxPage::default();
        page.data.items = vec![item(1, 300), item(2, 200), item(3, 100)];
        page.drawers = vec![Drawer {
            key: data::Fold::Bucket(0),
            name: "今天".into(),
            date: String::new(),
            entries: vec![Entry::Card(0), Entry::Card(1), Entry::Card(2)],
            fresh: true,
            suggest: false,
            newest: true,
        }];
        page.shown = vec![
            (0, 0, [0.0, 0.0, 100.0, 60.0]),
            (0, 1, [110.0, 0.0, 210.0, 60.0]),
            (0, 2, [220.0, 0.0, 320.0, 60.0]),
        ];

        // Ctrl+Click 选中第 1 张和第 3 张（或先点第 1 张设起点，再 Shift+Click 第 3 张连选 1..=3）。
        page.set_ctrl(true);
        page.toggle_selected(Id(1));
        assert_eq!(page.selected, HashSet::from([Id(1)]));
        page.select_range(Id(3));
        assert_eq!(page.selected, HashSet::from([Id(1), Id(2), Id(3)]));

        // 右键第 2 张（在选中集合内）：批量标为闪卡并清空选中态。
        page.run_card_act(CardAct::Flashcard(true), Entry::Card(1));
        assert!(page.selected.is_empty());
        let effs = page.take();
        assert_eq!(effs.len(), 1);
        match &effs[0] {
            Effect::Send(Request::Act(name, args, _)) => {
                assert_eq!(*name, "flashcard");
                assert_eq!(args["nodes"].as_array().unwrap().len(), 3);
            }
            _ => panic!("expected batch flashcard Request::Act"),
        }
    }

    #[test]
    fn folding_drawer_prunes_hidden_selection_and_back_clears_selection() {
        let item = |id: u128, ts: i64| Item { id: Id(id), title: format!("卡 {id}"), kind: "note".into(), ts, text: String::new(), file: None, dest: None, tint: None };
        let mut page = InboxPage::default();
        page.data.items = vec![item(1, 300), item(2, 200)];
        page.drawers = vec![
            Drawer { key: data::Fold::Bucket(0), name: "今天".into(), date: String::new(), entries: vec![Entry::Card(0)], fresh: true, suggest: false, newest: true },
            Drawer { key: data::Fold::Bucket(1), name: "本周".into(), date: String::new(), entries: vec![Entry::Card(1)], fresh: false, suggest: false, newest: true },
        ];
        page.selected = HashSet::from([Id(1), Id(2)]);

        // 折叠第 0 组（「今天」）：隐藏的 Id(1) 立即移出 selected，批量操作不会误删隐藏卡。
        page.toggle_node(0);
        assert_eq!(page.selected, HashSet::from([Id(2)]));
        assert_eq!(page.act_targets(Id(2)), vec![Id(2)]);

        // 多选非空时按 Esc（back）：先清空 selected 再退页。
        assert!(page.back());
        assert!(page.selected.is_empty());
        assert!(!page.back());
    }
}
