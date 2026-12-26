//! 白板托盘（restyle-v3.md 4.3 S2b、ui-redesign.md「白板托盘规矩」）：按 I 或点底部工具条的收集盒钮，从白板露出来那块的底下升起一块纸。
//! - 顶栏提供轻量标签「全部 / 卡片 / 白板」，以及和收集盒页同一条、同一份分组的「时间 / 主题」分段（时间 = 日期签，主题 = 主题名签）；
//! - 普通卡片：按住移动 4 px 起算拖，松在托盘上方 = `place` 到松手处；
//! - 白板项（读书白板、AI 演示板等）：
//!   * 点击在托盘内展开查看该白板里的全部子卡（顶栏显示「← 白板名」返回），可只把其中单张卡拖到主白板；
//!   * 直接按住白板项往托盘上方拖，可把整块白板作为子白板放到主白板落点处。

use std::{cmp::Reverse, collections::{HashMap, HashSet}};

use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
use kb_scene::draw::{Prim, Rect};
use kb_ui::{Cursor, Event, Flags, Icon, Ui, geom::contains};

use crate::{
    card_face::{self as card, What},
    inbox_page::{Entry, Group, Inbox, InboxPage, Item, what},
    layers::{self, COVER},
    measure::Measure,
    ops::Ticket,
    overlays::PageIn,
    paint,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    All,
    Cards,
    Boards,
}

/// 一块收集盒白板：在托盘内展开查看（并拖拽里面的单张卡）、或整块拖放到主白板上时的载荷。
#[derive(Clone, PartialEq, Eq)]
pub struct BoardRef {
    pub name: String,
    pub region: Id,
    pub frame: Option<Id>,
}

enum PressKind {
    Card(Id),
    Board(BoardRef),
}

/// 从收集盒页跨层拖出来的卡片栈（松手前一直跟着鼠标）。
struct ExternalCarry {
    nodes: Vec<Id>,
    at: [f32; 2],
}

/// 按下的那张卡或白板：按下时指针的位置、抓取偏移、是否已起算拖动。
struct Press {
    kind: PressKind,
    id: Id,
    from: [f32; 2],
    grab: [f32; 2],
    size: [f32; 2],
    dragging: bool,
}

#[derive(Default)]
pub struct Tray {
    /// 卡面样式覆盖的缓存（card_looks.rs），每帧先 sync。
    looks: crate::card_looks::Looks,
    pub open: bool,
    /// 点了右上的小圆钮：白板页面取走，切到收集盒页。
    pub to_page: bool,
    tab: Tab,
    /// 在托盘里原地展开着的收集盒白板（点它时设；离屏截图直接设）。
    pub expanded: Option<BoardRef>,
    /// 一行卡往左滚了多少（物理像素）。
    scroll: f32,
    press: Option<Press>,
    /// Ctrl+点击多选的卡片集合。
    selected_cards: HashSet<Id>,
    /// 当前主修饰键（由 intents.rs 同步）。
    ctrl: bool,
    /// 托盘内点击卡片待 intents.rs 结算（支持同帧 Ctrl+Click 切换选中而非打开）。
    pending_open: Option<Id>,
    /// 从收集盒页直接拖拽出柜后接力的卡片栈。
    external: Option<ExternalCarry>,
    /// 松手落在白板上的一张或一叠卡：（[(卡 id, 在收集盒白板里的原实例)], 松手处屏幕中心）。
    dropped_stack: Option<(Vec<(Id, Option<Id>)>, [f32; 2])>,
    /// 松手落在顶部导航或聊天区的卡片：（节点列表, 屏幕坐标, 是否来自收集盒页外拖）。
    dropped_nav: Option<(Vec<Id>, [f32; 2], bool)>,
    /// 松手落在白板上的整块白板：（白板信息，松手处屏幕中心）。
    dropped_board: Option<(BoardRef, [f32; 2])>,
    /// 放下时暂时隐藏对应的卡，回执失败按票号恢复。收集盒重取数据后以新列表为准。
    placed: HashMap<Id, Ticket>,
    placed_serial: u64,
    motion: Motion<f32>,
    /// 这一帧升起了几成（`rise` 推好，`frame` 和工具条都读这一份）。
    up: f32,
    measure: Measure,
    /// 卡版面缓存（和收集盒页同一种，`card::Layouts`）：托盘主视图按条目、展开的白板按卡 id；筛选、放走几张不重排。
    layouts: card::Layouts<Entry>,
    board_layouts: card::Layouts<Id>,
    /// 托盘主视图缓存：留下的条目和排好的一行。
    row: Option<(RowKey, Vec<Entry>, Strip)>,
    /// 展开某块白板时里面子卡和排好的一行。
    board_cards: Option<(BoardRowKey, Vec<Item>, Strip)>,
}

/// 排好的一行：每张卡的版面、卡左沿的偏移、分组签（偏移、宽、字）、整行宽（都是物理像素，不含滚动）。只有滚动每帧在变。
struct Strip {
    layouts: Vec<card::Layout>,
    offsets: Vec<f32>,
    tags: Vec<(f32, f32, String)>,
    content: f32,
}

/// 一行的来源：主视图 = 收集盒数据里的条目，展开的白板 = 它里面的卡。借着缓存，每帧不复制。
enum Src<'a> {
    Row(&'a Inbox, &'a [Entry]),
    Items(&'a [Item]),
}

impl<'a> Src<'a> {
    fn len(&self) -> usize {
        match self {
            Src::Row(_, order) => order.len(),
            Src::Items(items) => items.len(),
        }
    }

    fn what(&self, i: usize) -> Option<What<'a>> {
        match self {
            Src::Row(data, order) => what(data, *order.get(i)?),
            Src::Items(items) => items.get(i).map(What::Card),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct RowKey {
    serial: u64,
    theme: u64,
    dpr: u32,
    placed: usize,
    tab: Tab,
    group: Group,
    /// 日期签（今天 / 昨天）隔天要重排，和页的 Stamp 一样认日期。
    day: chrono::NaiveDate,
}

#[derive(Clone, Copy, PartialEq)]
struct BoardRowKey {
    rev: u64,
    theme: u64,
    dpr: u32,
    region: Id,
    frame: Option<Id>,
    placed: usize,
}

fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("tray").part(name)
}

/// 某块收集盒白板上直接摆着的实例：框（演示板、收回的子白板）是框的子项，区域是它根空间里的。
fn in_board(snap: &Snapshot, region: Id, frame: Option<Id>) -> impl Iterator<Item = &kb_domain::Instance> {
    snap.instances.iter().filter(move |i| match frame {
        Some(fid) => i.parent == Some(fid),
        None => i.region == region && i.parent.is_none(),
    })
}

/// 从快照里取出某块收集盒白板里的所有子卡，转成托盘可展示、可单张拖出的 `Item` 列表。
fn items_in_board(snap: &Snapshot, region: Id, frame: Option<Id>, placed: &HashMap<Id, Ticket>, chars: usize) -> Vec<Item> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for inst in in_board(snap, region, frame) {
        if placed.contains_key(&inst.node) || !seen.insert(inst.node) {
            continue;
        }
        let Some(node) = snap.nodes.get(&inst.node) else { continue };
        out.push(Item::from_node(node, chars));
    }
    out.sort_by_key(|it| Reverse(it.ts));
    out
}

/// 把一行卡排开：卡一张挨一张，标签变了在前面垫一个分组签（宽 = 字宽 + 两边）；返回每张卡的偏移、签的位置和整行宽。
fn strip_of(ui: &mut Ui, layouts: Vec<card::Layout>, labels: &[&str], cw: f32, gap: f32, tag_pad: f32, tag_gap: f32) -> Strip {
    let mut x = 0.0f32;
    let mut offsets = Vec::with_capacity(layouts.len());
    let mut tags: Vec<(f32, f32, String)> = Vec::new();
    let mut last: Option<&str> = None;
    for i in 0..layouts.len() {
        if let Some(label) = labels.get(i).copied()
            && last != Some(label)
        {
            if i > 0 {
                x += tag_gap;
            }
            let w = (ui.text_width("search_group", label) + tag_pad).min(cw);
            tags.push((x, w, label.to_owned()));
            x += w;
            last = Some(label);
        }
        offsets.push(x);
        x += cw + gap;
    }
    Strip { layouts, offsets, tags, content: (x - gap).max(0.0) }
}

/// 卡的标题荧光笔跟去处区域的色；白板没有。拖起的幽灵和原处用同一个（不然一拿起色就变）。
fn region<'a>(w: &What<'a>) -> Option<&'a str> {
    match w {
        What::Card(it) => it.tint.as_deref(),
        What::Board(_) => None,
    }
}

impl Tray {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.press = None;
        if !self.open {
            self.selected_cards.clear();
        }
    }

    pub(crate) fn cancel_drag(&mut self) -> bool {
        let active = self.external.take().is_some();
        self.press.take().is_some_and(|p| p.dragging) || active
    }

    /// Esc：若在托盘内展开了某块白板先返回托盘顶层，否则收起托盘。
    pub fn close(&mut self) -> bool {
        if self.cancel_drag() {
            return true;
        }
        self.selected_cards.clear();
        self.pending_open = None;
        if self.open && self.expanded.is_some() {
            self.expanded = None;
            self.scroll = 0.0;
            return true;
        }
        std::mem::take(&mut self.open)
    }

    /// 截图用：筛成只看白板。
    #[cfg(feature = "shots")]
    pub fn only_boards(&mut self) {
        self.tab = Tab::Boards;
    }

    /// 同步主修饰键（Ctrl/Command）状态。
    pub fn set_ctrl(&mut self, ctrl: bool) {
        self.ctrl = ctrl;
    }

    /// 切换托盘内某张卡的选中状态。
    pub fn toggle_selected(&mut self, cid: Id) {
        if !self.selected_cards.remove(&cid) {
            self.selected_cards.insert(cid);
        }
    }

    /// 取走待由 intents.rs 结合本帧修饰键判定的卡片点击。
    pub fn take_pending_open(&mut self) -> Option<Id> {
        self.pending_open.take()
    }

    /// 从收集盒页跨层掀帘子接力拖出一张或一叠卡：紧跟指针直到松手落到活白板或对话栏。
    pub fn carry_external(&mut self, nodes: Vec<Id>, pt: [f32; 2]) {
        self.press = None;
        self.external = (!nodes.is_empty()).then_some(ExternalCarry { nodes, at: pt });
    }

    /// 松手落在白板上的一张或一叠卡：（[(卡 id, 在收集盒白板上的原实例)], 屏幕像素中心）。
    pub fn take_drop_stack(&mut self) -> Option<(Vec<(Id, Option<Id>)>, [f32; 2])> {
        self.dropped_stack.take()
    }

    pub(crate) fn placing(&mut self, ticket: Ticket, nodes: Vec<Id>, serial: u64) {
        self.placed_serial = serial;
        self.placed.extend(nodes.into_iter().map(|id| (id, ticket)));
    }

    pub(crate) fn applied(&mut self, ticket: Ticket, rev: Option<u64>) {
        if rev.is_none() && !self.placed.is_empty() {
            let old = self.placed.len();
            self.placed.retain(|_, t| *t != ticket);
            if self.placed.len() != old {
                self.row = None;
                self.board_cards = None;
            }
        }
    }

    /// 聊天和顶部导航都交给同一份落点表。
    pub fn take_dropped_nav(&mut self) -> Option<(Vec<Id>, [f32; 2], bool)> {
        self.dropped_nav.take()
    }

    pub(crate) fn from_inbox(&self) -> bool {
        self.external.is_some()
    }

    /// 托盘此刻是否正拖着卡片（自身拖起或收集盒跨层接力）。
    pub fn dragging_cards(&self) -> bool {
        self.external.is_some() || self.press.as_ref().is_some_and(|p| p.dragging && matches!(p.kind, PressKind::Card(_)))
    }

    fn stack_for_card(&self, inbox: &InboxPage, cid: Id) -> Vec<Id> {
        match (&self.expanded, &self.board_cards, &self.row) {
            (Some(_), Some((_, items, _)), _) => self.stack_ids(&Src::Items(items), cid),
            (None, _, Some((_, order, _))) => self.stack_ids(&Src::Row(&inbox.data, order), cid),
            _ => vec![cid],
        }
    }

    /// 移交给日程页等外部接收方时取走正在拖的卡片节点 id 列表，并收起当前托盘拖起态。
    pub fn take_drag_cards(&mut self, inbox: &InboxPage) -> Vec<Id> {
        if let Some(ext) = self.external.take() {
            return ext.nodes;
        }
        let Some(pr) = self.press.take() else { return Vec::new() };
        match (pr.dragging, pr.kind) {
            (true, PressKind::Card(cid)) => {
                let nodes = self.stack_for_card(inbox, cid);
                self.selected_cards.clear();
                nodes
            }
            _ => Vec::new(),
        }
    }

    /// 松手落在白板上的整块白板：（白板信息，屏幕像素中心）。
    pub fn take_drop_board(&mut self) -> Option<(BoardRef, [f32; 2])> {
        self.dropped_board.take()
    }

    /// 这一帧点了什么：把手收起，小圆钮去收集盒页，顶栏标签切换筛选 / 分组 / 返回。
    pub fn handle(&mut self, events: &[Event], inbox: &mut InboxPage) {
        for e in events {
            if inbox.pick_group(e, id("group")) {
                self.scroll = 0.0;
                self.selected_cards.clear();
            }
            match *e {
                Event::Clicked(i) if i == id("handle") => {
                    self.expanded = None;
                    self.open = false;
                    self.press = None;
                    self.selected_cards.clear();
                }
                Event::Clicked(i) if i == id("inbox") => self.to_page = true,
                Event::Picked(i, k) if i == id("kind") => {
                    self.tab = [Tab::All, Tab::Cards, Tab::Boards][k.min(2)];
                    self.scroll = 0.0;
                    self.selected_cards.clear();
                }
                Event::Clicked(i) if i == id("board_back") => {
                    self.expanded = None;
                    self.scroll = 0.0;
                    self.selected_cards.clear();
                }
                _ => {}
            }
        }
    }

    /// 这一帧升起了几成（0 收着、1 到位），每帧在 `frame` 和摆工具条之前调一次。
    pub fn rise(&mut self, theme: &kb_theme::Theme, now: f64, reduced: bool) -> f32 {
        self.motion.reduced = reduced;
        self.up = self.motion.drive(0, f32::from(self.open), theme.transition(if self.open { "tray_up" } else { "tray_down" }), now);
        self.up
    }

    /// 托盘展开着时的面板矩形（白板卡片拖到这里松手即收回收集盒）。
    pub fn panel(&self, theme: &kb_theme::Theme, area: Rect, d: f32) -> Option<Rect> {
        (self.open && self.up > 0.0).then(|| layers::tray(theme, area, self.up, d).panel)
    }

    fn stack_ids(&self, src: &Src, cid: Id) -> Vec<Id> {
        if !self.selected_cards.contains(&cid) || self.selected_cards.len() <= 1 {
            return vec![cid];
        }
        let mut out = vec![cid];
        for i in 0..src.len() {
            if let Some(What::Card(it)) = src.what(i)
                && it.id != cid
                && self.selected_cards.contains(&it.id)
                && !out.contains(&it.id)
            {
                out.push(it.id);
            }
        }
        for &id in &self.selected_cards {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// 画一帧（调用方包在 `layers::COVER` 层里，这一帧先调过 `rise`）；drop_hover = 正拖着白板卡片悬在托盘上方。
    pub fn frame(&mut self, ui: &mut Ui, inbox: &mut InboxPage, f: &PageIn, drop_hover: bool) -> bool {
        let (theme, d, pointer) = (f.theme, f.dpr, f.input.pointer);
        self.looks.sync(f.snap, theme);
        let outside = |p: [f32; 2]| !contains(f.area, p) || (f.area[0] <= 0.0 && contains(layers::chat_fab(theme, f.win, d), p));
        if let Some(ext) = &mut self.external {
            let pt = pointer.unwrap_or(ext.at);
            ext.at = pt;
            let count = ext.nodes.len();
            let head = ext.nodes[0];
            ui.cursor_hold(Cursor::Grabbing);
            if let Some(node) = f.snap.nodes.get(&head) {
                let item = Item::from_node(node, f.settings.inbox.text_chars);
                let cw = paint::style(theme, &["inbox_card_tray"], None).size[0] * d;
                let w = What::Card(&item);
                let l = card::layout(theme, &mut self.measure, &w, cw, d, true, true);
                let at = [0.0, 0.0, cw, l.height()];
                let grab = [cw * 0.5, l.height() * 0.5];
                crate::inbox_page::draw_ghost_stack(ui, f, &self.looks, &w, &l, at, grab, pt, count, true, true);
            }
            if f.input.released {
                if let Some(ext) = self.external.take()
                    && let Some(p) = pointer
                {
                    if outside(p) {
                        self.dropped_nav = Some((ext.nodes, p, true));
                    } else {
                        let stack = ext.nodes.iter().copied().map(|id| (id, None)).collect();
                        self.dropped_stack = Some((stack, p));
                    }
                }
            } else if !f.input.down {
                self.external = None;
            }
        }
        let rise = self.up;
        if rise <= 0.0 {
            return self.motion.sweep() || self.external.is_some();
        }
        let r = layers::tray(theme, f.area, rise, d);
        let t = paint::style(theme, &["tray"], None);
        ui.surface(id("bg"), r.panel, "tray");
        if drop_hover {
            let m = &theme.edit.marquee;
            let mut ring = Vec::new();
            kb_scene::pencil::ring(&mut ring, r.panel, t.radius * d, t.corner, m.color.0, m.width * d);
            ui.prims(ring);
        }

        // 把手：顶部居中短横线；右上角展开整页收集盒钮。
        let handle = ui.hit(id("handle"), r.handle, "tray_handle", Flags::default(), Cursor::Hand);
        let (hw, hh, cy) = (handle.size[0] * d / 3.0, handle.band * d, r.panel[1] + (t.padding * d + handle.size[1] * d) / 2.0);
        let mid = (r.panel[0] + r.panel[2]) / 2.0;
        ui.prims([Prim::Fill { rect: [mid - hw / 2.0, cy - hh / 2.0, mid + hw / 2.0, cy + hh / 2.0], radius: hh / 2.0, corner: 1.0, color: handle.fill.0 }]);
        ui.icon_button_as(id("inbox"), r.inbox, Icon::Expand, "toolbar_glyph", Flags::default());

        // 顶栏左侧轻量导航：展开白板时为「← 白板名（可拖单张卡）」；顶层为「全部 / 卡片 / 白板」+「时间 / 主题」。
        let chip_st = theme.ui_style("chip", &[]);
        let chip_h = chip_st.size[1].max(24.0) * d;
        let nav_y = r.panel[1] + t.padding * d / 2.0;
        let nav = theme.ui_style("tray_nav", &[]);
        let nav_gap = nav.band * d;
        let mut nx = r.row[0];
        if let Some(exp) = &self.expanded {
            let back_w = nav.size[0] * d;
            ui.button_as(id("board_back"), [nx, nav_y, nx + back_w, nav_y + chip_h], Some(Icon::ChevronLeft), "返回", "chip", Flags::default());
            nx += back_w + nav_gap;
            ui.label([nx, nav_y, (r.inbox[0] - nav_gap).max(nx + nav.size[1] * d), nav_y + chip_h], &exp.name, "search_group");
        } else {
            // 筛选和分组是同一种分段（页上的那一种）：每档宽取 [ui.inbox_switch] 的半宽，两条之间一个 nav_gap。
            let sw = theme.ui_style("inbox_switch", &[]).size.map(|v| v * d);
            let seg = |at: f32, n: usize| [at, nav_y + (chip_h - sw[1]) / 2.0, at + sw[0] / 2.0 * n as f32, nav_y + (chip_h + sw[1]) / 2.0];
            let kinds = seg(nx, 3);
            ui.segmented(id("kind"), kinds, &["全部", "卡片", "白板"], self.tab as usize);
            InboxPage::group_switch(ui, id("group"), seg(kinds[2] + nav_gap, 2), inbox.group);
        }

        // 数据同步
        inbox.refresh(f);
        if inbox.serial() != self.placed_serial {
            self.placed.clear();
            self.placed_serial = inbox.serial();
        }
        let spec = paint::style(theme, &["inbox_card_tray"], None);
        let cw = spec.size[0] * d;
        let gap = t.band * d;
        // 签的字样自带左右内边距：宽 = 字宽 + 两边。
        let tag_pad = theme.ui_style("search_group", &[]).padding * 2.0 * d;
        let lay = card::LayoutKey { serial: inbox.serial(), theme: theme.version, dpr: d.to_bits(), col: cw.to_bits(), dated: true, tray: true };

        // 当前这一行：缓存没过期就直接借，过期了才筛选、排版、定偏移。
        if let Some(exp) = &self.expanded {
            let bkey = BoardRowKey { rev: f.snap.rev, theme: theme.version, dpr: d.to_bits(), region: exp.region, frame: exp.frame, placed: self.placed.len() };
            if self.board_cards.as_ref().is_none_or(|(k, ..)| *k != bkey) {
                let items = items_in_board(f.snap, exp.region, exp.frame, &self.placed, f.settings.inbox.text_chars);
                self.board_layouts.fit(lay);
                let layouts = items.iter().map(|it| self.board_layouts.get_or(it.id, || card::layout(theme, &mut self.measure, &What::Card(it), cw, d, true, true)).clone()).collect();
                let strip = strip_of(ui, layouts, &[], cw, gap, tag_pad, gap * 0.5);
                self.board_cards = Some((bkey, items, strip));
            }
        } else {
            let key = RowKey { serial: inbox.serial(), theme: theme.version, dpr: d.to_bits(), placed: self.placed.len(), tab: self.tab, group: inbox.group, day: crate::inbox_page::day(f.unix) };
            if self.row.as_ref().is_none_or(|(k, ..)| *k != key) {
                // 页那一份平铺条目（时间 = 日期签，主题 = 主题名签）只按标签页和已放走的卡筛一遍。
                let keep = |e: &Entry| match (self.tab, e) {
                    (Tab::Cards, Entry::Board(_)) | (Tab::Boards, Entry::Card(_)) => false,
                    _ => what(&inbox.data, *e).is_some_and(|w| !self.placed.contains_key(&w.id())),
                };
                let (order, labels): (Vec<Entry>, Vec<&str>) = inbox.flat().iter().filter(|(e, _)| keep(e)).map(|(e, l)| (*e, l.as_str())).unzip();
                self.layouts.fit(lay);
                let layouts = order.iter().filter_map(|e| what(&inbox.data, *e).map(|w| self.layouts.get_or(*e, || card::layout(theme, &mut self.measure, &w, cw, d, true, true)).clone())).collect();
                let strip = strip_of(ui, layouts, &labels, cw, gap, tag_pad, gap * 0.5);
                self.row = Some((key, order, strip));
            }
        }
        let (src, strip) = match (&self.expanded, &self.board_cards, &self.row) {
            (Some(_), Some((_, items, strip)), _) => (Src::Items(items), strip),
            (None, _, Some((_, order, strip))) => (Src::Row(&inbox.data, order), strip),
            _ => unreachable!("上面刚排好"),
        };
        let n = src.len();

        // 一行摆在面板里：只有滚动每帧在变。
        let row_top = r.row[1].max(nav_y + chip_h + nav.band * d);
        let row_area: Rect = [r.row[0], row_top, r.row[2], r.row[3]];
        let view_w = row_area[2] - row_area[0];
        let over = pointer.is_some_and(|p| contains(r.panel, p));
        if over && self.press.is_none() {
            self.scroll += f.input.wheel;
        }
        self.scroll = self.scroll.clamp(0.0, (strip.content - view_w).max(0.0));
        let x0 = row_area[0] - self.scroll;
        let rect = |i: usize| -> Rect {
            let x = x0 + strip.offsets[i];
            [x, row_area[1], x + cw, row_area[1] + strip.layouts[i].height()]
        };

        // 按下 / 拖 / 松手：卡片和白板均支持拖出到主白板或左侧对话栏；Ctrl+点多选卡片；点击白板在托盘内展开查看子卡。
        let hit = pointer.filter(|p| contains(row_area, *p) && ui.top(*p) == COVER).and_then(|p| (0..n).find(|&i| contains(rect(i), p)));
        if f.input.pressed {
            if let (Some(i), Some(p), Some(w)) = (hit, pointer, hit.and_then(|i| src.what(i))) {
                let at = rect(i);
                let kind = match &w {
                    What::Card(it) => PressKind::Card(it.id),
                    What::Board(b) => PressKind::Board(BoardRef { name: b.name.clone(), region: b.region, frame: b.frame }),
                };
                self.press = Some(Press {
                    kind,
                    id: w.id(),
                    from: p,
                    grab: [p[0] - at[0], p[1] - at[1]],
                    size: [at[2] - at[0], at[3] - at[1]],
                    dragging: false,
                });
            } else if !self.ctrl && pointer.is_some_and(|p| contains(row_area, p) && ui.top(p) == COVER) {
                self.selected_cards.clear();
            }
        }
        if let (Some(pr), Some(p)) = (&mut self.press, pointer)
            && (f.input.down || f.input.released)
            && !pr.dragging
            && crate::press::beyond(pr.from, p, theme, d)
        {
            pr.dragging = true;
        }
        if f.input.released
            && let Some(pr) = self.press.take()
        {
            let stack_ids = match &pr.kind {
                PressKind::Card(cid) if pr.dragging => self.stack_ids(&src, *cid),
                _ => Vec::new(),
            };
            match (pr.dragging, pointer, pr.kind) {
                (true, Some(p), PressKind::Card(_)) if outside(p) => {
                    self.dropped_nav = Some((stack_ids, p, false));
                    self.selected_cards.clear();
                }
                (true, Some(p), PressKind::Card(_)) if p[1] < r.panel[1] && contains(f.area, p) => {
                    let center = [p[0] - pr.grab[0] + pr.size[0] / 2.0, p[1] - pr.grab[1] + pr.size[1] / 2.0];
                    // 从展开的收集盒白板里拖出的卡已经有一个实例：交出它，让白板页挪它而不是再摆一个。
                    let stack = stack_ids
                        .iter()
                        .copied()
                        .map(|cid| {
                            let from = self.expanded.as_ref().and_then(|e| in_board(f.snap, e.region, e.frame).find(|i| i.node == cid)).map(|i| i.id);
                            (cid, from)
                        })
                        .collect();
                    self.dropped_stack = Some((stack, center));
                    self.selected_cards.clear();
                }
                (true, Some(p), PressKind::Board(b)) if p[1] < r.panel[1] && contains(f.area, p) => {
                    let center = [p[0] - pr.grab[0] + pr.size[0] / 2.0, p[1] - pr.grab[1] + pr.size[1] / 2.0];
                    self.dropped_board = Some((b, center));
                }
                (false, _, PressKind::Board(b)) => {
                    // 点击收集盒里的白板：在托盘内原地展开查看里面的卡片，方便挑单张卡拖上白板。
                    self.expanded = Some(BoardRef { name: b.name, region: b.region, frame: b.frame });
                    self.scroll = 0.0;
                    self.selected_cards.clear();
                }
                (false, _, PressKind::Card(cid)) => {
                    if self.ctrl {
                        if !self.selected_cards.remove(&cid) {
                            self.selected_cards.insert(cid);
                        }
                    } else {
                        self.selected_cards.clear();
                        self.pending_open = Some(cid);
                    }
                }
                _ => {}
            }
        }

        if !f.input.down { self.press = None; }

        // 画：分组签（日期 / 主题名）+ 卡片 / 白板；拖着的那叠原处留淡影，幽灵单独画在最上面。
        for (dx, tw, label) in &strip.tags {
            let x = x0 + *dx;
            if x + tw >= row_area[0] && x <= row_area[2] {
                ui.label([x, row_area[1], x + tw, row_area[1] + chip_h], label, "search_group");
            }
        }
        let ghost = paint::style(theme, &["tray_ghost"], None);
        let accent = paint::style(theme, &["inbox_dot"], None).fill.0;
        let card_st = paint::style(theme, &["inbox_card"], None);
        let mut out = vec![Prim::Clip { rect: r.panel, radius: t.radius * d, corner: t.corner }];
        let held = self.press.as_ref().filter(|p| p.dragging);
        let lifted = held.map(|p| p.id);
        let dragged_stack = match held.map(|p| &p.kind) {
            Some(PressKind::Card(cid)) => self.stack_ids(&src, *cid),
            _ => Vec::new(),
        };
        for i in 0..n {
            let at = rect(i);
            if at[2] < row_area[0] - gap || at[0] > row_area[2] + gap {
                continue;
            }
            let Some(w) = src.what(i) else { continue };
            let l = &strip.layouts[i].at(at);
            let region = region(&w);
            let hover = lifted.is_none() && pointer.is_some_and(|p| contains(at, p) && ui.top(p) == COVER);
            let paint = card::Paint { snap: f.snap, looks: &self.looks, l, hover, tint: region, tray: true, dated: true, chip: None };
            let faint = lifted == Some(w.id()) || dragged_stack.contains(&w.id());
            if faint {
                out.push(Prim::Layer { clip: at, alpha: ghost.opacity, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] });
            }
            card::draw(&mut out, theme, &w, &paint, d);
            if faint {
                out.push(Prim::Unlayer);
            }
            if !faint && self.selected_cards.contains(&w.id()) {
                kb_scene::pencil::ring(&mut out, at, card_st.radius * d, card_st.corner, accent, 2.0 * d);
            }
        }
        out.push(Prim::Unclip);
        ui.prims(out);
        if held.is_some() {
            ui.cursor_hold(Cursor::Grabbing);
        }
        if let (Some(pr), Some(p)) = (held, pointer)
            && let Some(i) = (0..n).find(|&i| src.what(i).map(|w| w.id()) == lifted)
            && let Some(w) = src.what(i)
        {
            let at = &rect(i);
            let l = &strip.layouts[i].at(*at);
            let stack_count = match pr.kind {
                PressKind::Card(_) => dragged_stack.len(),
                PressKind::Board(_) => 1,
            };
            crate::inbox_page::draw_ghost_stack(ui, f, &self.looks, &w, l, *at, pr.grab, p, stack_count, true, true);
        }
        self.motion.sweep() || held.is_some() || self.external.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_delivery_restores_only_its_own_cards() {
        let mut tray = Tray::default();
        tray.placing(1, vec![Id(10), Id(11)], 0);
        tray.placing(2, vec![Id(12)], 0);
        tray.applied(2, Some(50));
        tray.applied(1, None);
        assert_eq!(tray.placed, HashMap::from([(Id(12), 2)]));
    }

    #[test]
    fn tray_selection_and_external_carry_round_trip() {
        let mut tray = Tray::default();
        tray.toggle_selected(Id(10));
        tray.toggle_selected(Id(20));
        assert!(tray.selected_cards.contains(&Id(10)));
        assert!(tray.selected_cards.contains(&Id(20)));
        tray.toggle_selected(Id(10));
        assert!(!tray.selected_cards.contains(&Id(10)));

        tray.carry_external(vec![Id(20), Id(30)], [100.0, 200.0]);
        assert!(tray.external.is_some());
        tray.carry_external(Vec::new(), [0.0, 0.0]);
        assert!(tray.external.is_none());
    }
}
