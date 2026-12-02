//! 白板托盘（restyle-v3.md 4.3 S2b、ui-redesign.md「白板托盘规矩」）：按 I 或点底部工具条的收集盒钮，从白板露出来那块的底下升起一块纸。
//! - 顶栏提供轻量标签「全部 / 卡片 / 白板」，以及和收集盒页同一条、同一份分组的「时间 / 主题」分段（时间 = 日期签，主题 = 主题名签）；
//! - 普通卡片：按住移动 4 px 起算拖，松在托盘上方 = `place` 到松手处；
//! - 白板项（读书白板、AI 演示板等）：
//!   * 点击在托盘内展开查看该白板里的全部子卡（顶栏显示「← 白板名」返回），可只把其中单张卡拖到主白板；
//!   * 直接按住白板项往托盘上方拖，可把整块白板作为子白板放到主白板落点处。

use std::{cmp::Reverse, collections::HashSet};

use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
use kb_scene::draw::{Prim, Rect};
use kb_ui::{Cursor, Event, Flags, Icon, Ui, geom::contains};

use crate::{
    card_face::{self as card, What},
    inbox_page::{Entry, Group, Inbox, InboxPage, Item, pick, what},
    layers::{self, COVER},
    measure::Measure,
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
    /// 松手落在白板上的单张卡：（卡 id，从收集盒白板里拖出时它在那块白板上的实例，松手处屏幕中心）。
    dropped: Option<(Id, Option<Id>, [f32; 2])>,
    /// 松手落在白板上的整块白板：（白板信息，松手处屏幕中心）。
    dropped_board: Option<(BoardRef, [f32; 2])>,
    /// 已放上白板、数据还没回来的卡（收集盒下一次数据回来就清空，避免 place 失败后卡片永久消失）。
    placed: HashSet<Id>,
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
fn items_in_board(snap: &Snapshot, region: Id, frame: Option<Id>, placed: &HashSet<Id>, chars: usize) -> Vec<Item> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for inst in in_board(snap, region, frame) {
        if placed.contains(&inst.node) || !seen.insert(inst.node) {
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
    }

    /// Esc：若在托盘内展开了某块白板先返回托盘顶层，否则收起托盘。
    pub fn close(&mut self) -> bool {
        self.press = None;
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

    /// 松手落在白板上的单张卡：（卡 id，它在收集盒白板上的实例（有就挪它、不另建），屏幕像素中心）。
    pub fn take_drop(&mut self) -> Option<(Id, Option<Id>, [f32; 2])> {
        self.dropped.take()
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
            }
            match *e {
                Event::Clicked(i) if i == id("handle") => {
                    self.expanded = None;
                    self.open = false;
                    self.press = None;
                }
                Event::Clicked(i) if i == id("inbox") => self.to_page = true,
                Event::Picked(i, k) if i == id("kind") => {
                    self.tab = [Tab::All, Tab::Cards, Tab::Boards][k.min(2)];
                    self.scroll = 0.0;
                }
                Event::Clicked(i) if i == id("board_back") => {
                    self.expanded = None;
                    self.scroll = 0.0;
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

    /// 画一帧（调用方包在 `layers::COVER` 层里，这一帧先调过 `rise`）；drop_hover = 正拖着白板卡片悬在托盘上方。
    pub fn frame(&mut self, ui: &mut Ui, inbox: &mut InboxPage, f: &PageIn, drop_hover: bool) -> bool {
        let (theme, d, pointer) = (f.theme, f.dpr, f.input.pointer);
        self.looks.sync(f.snap, theme);
        let rise = self.up;
        if rise <= 0.0 {
            return self.motion.sweep();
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
        ui.claim(r.panel);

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
                    _ => what(&inbox.data, *e).is_some_and(|w| !self.placed.contains(&w.id())),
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

        // 按下 / 拖 / 松手：卡片和白板均支持拖出到主白板；点击白板在托盘内展开查看子卡。
        let hit = pointer.filter(|p| contains(row_area, *p) && ui.top(*p) == COVER).and_then(|p| (0..n).find(|&i| contains(rect(i), p)));
        if f.input.pressed
            && let (Some(i), Some(p), Some(w)) = (hit, pointer, hit.and_then(|i| src.what(i)))
        {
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
        }
        if let (Some(pr), Some(p)) = (&mut self.press, pointer)
            && f.input.down
            && !pr.dragging
            && crate::press::beyond(pr.from, p, theme, d)
        {
            pr.dragging = true;
        }
        if f.input.released
            && let Some(pr) = self.press.take()
        {
            match (pr.dragging, pointer, pr.kind) {
                (true, Some(p), PressKind::Card(cid)) if p[1] < r.panel[1] && contains(f.area, p) => {
                    let center = [p[0] - pr.grab[0] + pr.size[0] / 2.0, p[1] - pr.grab[1] + pr.size[1] / 2.0];
                    // 从展开的收集盒白板里拖出的卡已经有一个实例：交出它，让白板页挪它而不是再摆一个。
                    let from = self.expanded.as_ref().and_then(|e| in_board(f.snap, e.region, e.frame).find(|i| i.node == cid)).map(|i| i.id);
                    self.dropped = Some((cid, from, center));
                    self.placed.insert(cid);
                    self.placed_serial = inbox.serial();
                }
                (true, Some(p), PressKind::Board(b)) if p[1] < r.panel[1] && contains(f.area, p) => {
                    let center = [p[0] - pr.grab[0] + pr.size[0] / 2.0, p[1] - pr.grab[1] + pr.size[1] / 2.0];
                    self.dropped_board = Some((b, center));
                }
                (false, _, PressKind::Board(b)) => {
                    // 点击收集盒里的白板：在托盘内原地展开查看里面的卡片，方便挑单张卡拖上白板。
                    self.expanded = Some(BoardRef { name: b.name, region: b.region, frame: b.frame });
                    self.scroll = 0.0;
                }
                (false, _, PressKind::Card(cid)) => {
                    if let Some(w) = (0..n).find_map(|i| src.what(i).filter(|w| w.id() == cid)) {
                        inbox.out.push(pick(&w));
                    }
                }
                _ => {}
            }
        }

        // 画：分组签（日期 / 主题名）+ 卡片 / 白板；拖着的那张原处留淡影，幽灵单独画在最上面。
        for (dx, tw, label) in &strip.tags {
            let x = x0 + *dx;
            if x + tw >= row_area[0] && x <= row_area[2] {
                ui.label([x, row_area[1], x + tw, row_area[1] + chip_h], label, "search_group");
            }
        }
        let ghost = paint::style(theme, &["tray_ghost"], None);
        let mut out = vec![Prim::Clip { rect: r.panel, radius: t.radius * d, corner: t.corner }];
        let lifted = self.press.as_ref().filter(|p| p.dragging).map(|p| p.id);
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
            let faint = lifted == Some(w.id());
            if faint {
                out.push(Prim::Layer { clip: at, alpha: ghost.opacity, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] });
            }
            card::draw(&mut out, theme, &w, &paint, d);
            if faint {
                out.push(Prim::Unlayer);
            }
        }
        out.push(Prim::Unclip);
        ui.prims(out);
        let held = self.press.as_ref().filter(|p| p.dragging);
        if held.is_some() {
            ui.cursor_hold(Cursor::Grabbing);
        }
        if let (Some(pr), Some(p)) = (held, pointer)
            && let Some(i) = (0..n).find(|&i| src.what(i).map(|w| w.id()) == lifted)
            && let Some(w) = src.what(i)
        {
            let at = &rect(i);
            let l = &strip.layouts[i].at(*at);
            let (s, c) = ghost.lift.to_radians().sin_cos();
            let g = [at[0] + pr.grab[0], at[1] + pr.grab[1]];
            let (e, y) = (p[0] - (c * g[0] - s * g[1]), p[1] - (s * g[0] + c * g[1]));
            let m = ghost.band * d;
            let mut out = vec![Prim::Layer { clip: [at[0] - m, at[1] - m, at[2] + m, at[3] + m], alpha: 1.0, transform: [c, s, -s, c, e, y] }];
            card::draw(&mut out, theme, &w, &card::Paint { snap: f.snap, looks: &self.looks, l, hover: true, tint: region(&w), tray: true, dated: true, chip: None }, d);
            out.push(Prim::Unlayer);
            ui.prims(out);
        }
        self.motion.sweep() | held.is_some()
    }
}
