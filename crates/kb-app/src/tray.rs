//! 白板托盘（restyle-v3.md 4.3 S2b、ui-redesign.md「白板托盘规矩」）：按 I 或点底部工具条的收集盒钮，从白板露出来那块的底下升起一块纸。
//! - 顶栏提供轻量标签「全部 / 卡片 / 白板」以及「按日期」分组开关；
//! - 普通卡片：按住移动 4 px 起算拖，松在托盘上方 = `place` 到松手处；
//! - 白板项（读书白板、AI 演示板等）：
//!   * 点击在托盘内展开查看该白板里的全部子卡（顶栏显示「← 白板名」返回），可只把其中单张卡拖到主白板；
//!   * 直接按住白板项往托盘上方拖，可把整块白板作为子白板放到主白板落点处。

use std::{cmp::Reverse, collections::HashSet};

use chrono::{Local, TimeZone};
use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
use kb_scene::draw::{Prim, Rect};
use kb_ui::{Cursor, Event, Flags, Icon, Ui, geom::contains};

use crate::{
    inbox_page::{
        Entry, InboxPage, Item,
        card::{self, What},
        pick, what,
    },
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

/// 托盘内展开的某块白板（查看并拖拽里面的单张卡）。
#[derive(Clone, PartialEq, Eq)]
struct Expanded {
    name: String,
    region: Id,
    frame: Option<Id>,
}

/// 整块白板被拖放到主白板上时的载荷。
#[derive(Clone)]
pub struct DroppedBoard {
    pub name: String,
    pub region: Id,
    pub frame: Option<Id>,
}

enum PressKind {
    Card(Id),
    Board(DroppedBoard),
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
    pub open: bool,
    /// 点了右上的小圆钮：白板页面取走，切到收集盒页。
    pub to_page: bool,
    tab: Tab,
    by_date: bool,
    expanded: Option<Expanded>,
    /// 一行卡往左滚了多少（物理像素）。
    scroll: f32,
    press: Option<Press>,
    /// 松手落在白板上的单张卡：（卡 id，从收集盒白板里拖出时它在那块白板上的实例，松手处屏幕中心）。
    dropped: Option<(Id, Option<Id>, [f32; 2])>,
    /// 松手落在白板上的整块白板：（白板信息，松手处屏幕中心）。
    dropped_board: Option<(DroppedBoard, [f32; 2])>,
    /// 已放上白板、数据还没回来的卡（收集盒下一次数据回来就清空，避免 place 失败后卡片永久消失）。
    placed: HashSet<Id>,
    placed_serial: u64,
    motion: Motion<f32>,
    /// 这一帧升起了几成（`rise` 推好，`frame` 和工具条都读这一份）。
    up: f32,
    measure: Measure,
    /// 托盘主视图缓存。
    row: Option<(RowKey, Vec<Entry>, Vec<card::Layout>)>,
    /// 展开某块白板时里面子卡的缓存。
    board_cards: Option<(BoardRowKey, Vec<Item>, Vec<card::Layout>)>,
}

#[derive(Clone, Copy, PartialEq)]
struct RowKey {
    serial: u64,
    theme: u64,
    dpr: u32,
    placed: usize,
    tab: u8,
    by_date: bool,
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

fn date_badge(ts: i64, now_unix: i64) -> String {
    if ts <= 0 {
        return "更早".into();
    }
    let Some(t) = Local.timestamp_opt(ts, 0).single() else { return "更早".into() };
    let Some(n) = Local.timestamp_opt(now_unix, 0).single() else { return t.format("%m.%d").to_string() };
    let days = (n.date_naive() - t.date_naive()).num_days();
    match days {
        0 => "今天".into(),
        1 => "昨天".into(),
        _ => t.format("%m.%d").to_string(),
    }
}

/// 某块收集盒白板上直接摆着的实例：框（演示板、收回的子白板）是框的子项，区域是它根空间里的。
fn in_board(snap: &Snapshot, region: Id, frame: Option<Id>) -> impl Iterator<Item = &kb_domain::Instance> {
    snap.instances.iter().filter(move |i| match frame {
        Some(fid) => i.parent == Some(fid),
        None => i.region == region && i.parent.is_none(),
    })
}

/// 从快照里取出某块收集盒白板里的所有子卡，转成托盘可展示、可单张拖出的 `Item` 列表。
fn items_in_board(snap: &Snapshot, region: Id, frame: Option<Id>, placed: &HashSet<Id>) -> Vec<Item> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for inst in in_board(snap, region, frame) {
        if placed.contains(&inst.node) || !seen.insert(inst.node) {
            continue;
        }
        let Some(node) = snap.nodes.get(&inst.node) else { continue };
        let text: String = node
            .body
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("!["))
            .take(3)
            .collect::<Vec<_>>()
            .join("\n");
        let file = kb_domain::media::first(&node.body).map(|(p, _)| p);
        let ts = (node.id.millis() / 1000) as i64;
        out.push(Item {
            id: node.id,
            title: node.title.clone(),
            kind: node.kind.clone(),
            ts,
            text,
            file,
            dest: None,
            tint: None,
        });
    }
    out.sort_by_key(|it| Reverse(it.ts));
    out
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

    /// 松手落在白板上的单张卡：（卡 id，它在收集盒白板上的实例（有就挪它、不另建），屏幕像素中心）。
    pub fn take_drop(&mut self) -> Option<(Id, Option<Id>, [f32; 2])> {
        self.dropped.take()
    }

    /// 松手落在白板上的整块白板：（白板信息，屏幕像素中心）。
    pub fn take_drop_board(&mut self) -> Option<(DroppedBoard, [f32; 2])> {
        self.dropped_board.take()
    }

    /// 这一帧点了什么：把手收起，小圆钮去收集盒页，顶栏标签切换筛选 / 日期 / 返回。
    pub fn handle(&mut self, events: &[Event]) {
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("handle") => {
                    self.expanded = None;
                    self.open = false;
                    self.press = None;
                }
                Event::Clicked(i) if i == id("inbox") => self.to_page = true,
                Event::Clicked(i) if i == id("tab_all") => {
                    self.tab = Tab::All;
                    self.scroll = 0.0;
                }
                Event::Clicked(i) if i == id("tab_cards") => {
                    self.tab = Tab::Cards;
                    self.scroll = 0.0;
                }
                Event::Clicked(i) if i == id("tab_boards") => {
                    self.tab = Tab::Boards;
                    self.scroll = 0.0;
                }
                Event::Clicked(i) if i == id("by_date") => {
                    self.by_date = !self.by_date;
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

        // 顶栏左侧轻量导航：展开白板时为「← 白板名（可拖单张卡）」；顶层为「全部 / 卡片 / 白板」+「按日期」。
        let chip_st = theme.ui_style("chip", &[]);
        let chip_h = chip_st.size[1].max(24.0) * d;
        let nav_y = r.panel[1] + t.padding * d / 2.0;
        let nav_gap = 6.0 * d;
        let mut nx = r.row[0];
        if let Some(exp) = &self.expanded {
            let back_w = 56.0 * d;
            ui.button_as(id("board_back"), [nx, nav_y, nx + back_w, nav_y + chip_h], Some(Icon::ChevronLeft), "返回", "chip", Flags::default());
            nx += back_w + nav_gap;
            let title = format!("{} · 拖拽单张卡片到白板", exp.name);
            ui.label([nx, nav_y, (r.inbox[0] - nav_gap).max(nx + 40.0 * d), nav_y + chip_h], &title, "search_group");
        } else {
            for (tag, label, on) in [
                ("tab_all", "全部", self.tab == Tab::All),
                ("tab_cards", "卡片", self.tab == Tab::Cards),
                ("tab_boards", "白板", self.tab == Tab::Boards),
                ("by_date", "按日期", self.by_date),
            ] {
                let w = (kb_scene::measure::width(label, chip_st.title.size, chip_st.title.tracking) + chip_st.padding * 2.0) * d + 8.0 * d;
                ui.button_as(id(tag), [nx, nav_y, nx + w, nav_y + chip_h], None, label, "chip", Flags { selected: on, disabled: false });
                nx += w + nav_gap;
            }
        }

        // 数据同步
        inbox.refresh(f);
        let data = &inbox.data;
        if inbox.serial() != self.placed_serial {
            self.placed.clear();
            self.placed_serial = inbox.serial();
        }
        let spec = paint::style(theme, &["inbox_card_tray"], None);
        let cw = spec.size[0] * d;
        let gap = t.band * d;

        // 组装当前要显示的条目与排版
        let (whats, layouts_owned): (Vec<What<'_>>, Vec<card::Layout>) = if let Some(exp) = &self.expanded {
            let bkey = BoardRowKey { rev: f.snap.rev, theme: theme.version, dpr: d.to_bits(), region: exp.region, frame: exp.frame, placed: self.placed.len() };
            if self.board_cards.as_ref().is_none_or(|(k, ..)| *k != bkey) {
                let items = items_in_board(f.snap, exp.region, exp.frame, &self.placed);
                let layouts = items.iter().map(|it| card::layout(theme, &mut self.measure, &What::Card(it), cw, d, true)).collect();
                self.board_cards = Some((bkey, items, layouts));
            }
            let Some((_, items, layouts)) = self.board_cards.as_ref() else { unreachable!() };
            (items.iter().map(What::Card).collect(), layouts.clone())
        } else {
            let tab_id = match self.tab {
                Tab::All => 0,
                Tab::Cards => 1,
                Tab::Boards => 2,
            };
            let key = RowKey { serial: inbox.serial(), theme: theme.version, dpr: d.to_bits(), placed: self.placed.len(), tab: tab_id, by_date: self.by_date };
            if self.row.as_ref().is_none_or(|(k, ..)| *k != key) {
                let mut order: Vec<Entry> = match self.tab {
                    Tab::All => (0..data.items.len()).map(Entry::Card).chain((0..data.boards.len()).map(Entry::Board)).collect(),
                    Tab::Cards => (0..data.items.len()).map(Entry::Card).collect(),
                    Tab::Boards => (0..data.boards.len()).map(Entry::Board).collect(),
                };
                order.retain(|e| what(data, *e).is_some_and(|w| !self.placed.contains(&w.id())));
                order.sort_by_key(|e| Reverse(what(data, *e).map_or(0, |w| w.ts())));
                let layouts = order.iter().filter_map(|e| what(data, *e)).map(|w| card::layout(theme, &mut self.measure, &w, cw, d, true)).collect();
                self.row = Some((key, order, layouts));
            }
            let Some((_, order, layouts)) = self.row.as_ref() else { unreachable!() };
            (order.iter().filter_map(|e| what(data, *e)).collect(), layouts.clone())
        };

        // 计算每张卡（以及「按日期」模式下的日期标签）的水平位置
        let row_top = r.row[1].max(nav_y + chip_h + 6.0 * d);
        let row_area: Rect = [r.row[0], row_top, r.row[2], r.row[3]];
        let date_w = 46.0 * d;
        let mut x_cursor = 0.0f32;
        let mut offsets: Vec<f32> = Vec::with_capacity(whats.len());
        let mut date_tags: Vec<(f32, String)> = Vec::new();
        let mut last_day: Option<String> = None;
        for (i, w) in whats.iter().enumerate() {
            if self.by_date && self.expanded.is_none() {
                let day = date_badge(w.ts(), f.unix);
                if last_day.as_deref() != Some(day.as_str()) {
                    if i > 0 {
                        x_cursor += gap * 0.5;
                    }
                    date_tags.push((x_cursor, day.clone()));
                    x_cursor += date_w;
                    last_day = Some(day);
                }
            }
            offsets.push(x_cursor);
            x_cursor += cw + gap;
        }
        let content = (x_cursor - gap).max(0.0);
        let view_w = row_area[2] - row_area[0];
        let over = pointer.is_some_and(|p| contains(r.panel, p));
        if over && self.press.is_none() {
            self.scroll += f.input.wheel;
        }
        self.scroll = self.scroll.clamp(0.0, (content - view_w).max(0.0));
        let rects: Vec<Rect> = layouts_owned
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let x = row_area[0] - self.scroll + offsets[i];
                [x, row_area[1], x + cw, row_area[1] + l.height()]
            })
            .collect();

        // 按下 / 拖 / 松手：卡片和白板均支持拖出到主白板；点击白板在托盘内展开查看子卡。
        let hit = pointer.filter(|p| contains(row_area, *p) && ui.top(*p) == COVER).and_then(|p| rects.iter().position(|c| contains(*c, p)));
        if f.input.pressed
            && let (Some(i), Some(p)) = (hit, pointer)
        {
            let kind = match &whats[i] {
                What::Card(it) => PressKind::Card(it.id),
                What::Board(b) => PressKind::Board(DroppedBoard { name: b.name.clone(), region: b.region, frame: b.frame }),
            };
            self.press = Some(Press {
                kind,
                id: whats[i].id(),
                from: p,
                grab: [p[0] - rects[i][0], p[1] - rects[i][1]],
                size: [rects[i][2] - rects[i][0], rects[i][3] - rects[i][1]],
                dragging: false,
            });
        }
        let threshold = paint::style(theme, &["tray_ghost"], None).padding * d;
        if let (Some(pr), Some(p)) = (&mut self.press, pointer)
            && f.input.down
            && !pr.dragging
            && (p[0] - pr.from[0]).hypot(p[1] - pr.from[1]) > threshold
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
                    self.expanded = Some(Expanded { name: b.name, region: b.region, frame: b.frame });
                    self.scroll = 0.0;
                }
                (false, _, PressKind::Card(cid)) => {
                    if let Some(w) = whats.iter().find(|w| w.id() == cid) {
                        inbox.out.push(pick(w));
                    }
                }
                _ => {}
            }
        }

        // 画：日期分组签 + 卡片 / 白板；拖着的那张原处留淡影，幽灵单独画在最上面。
        if self.by_date && self.expanded.is_none() {
            for (dx, day) in &date_tags {
                let x = row_area[0] - self.scroll + *dx;
                if x + date_w >= row_area[0] && x <= row_area[2] {
                    ui.label([x, row_area[1], x + date_w, row_area[1] + chip_h], day, "search_group");
                }
            }
        }
        let ghost = paint::style(theme, &["tray_ghost"], None);
        let mut out = vec![Prim::Clip { rect: r.panel, radius: t.radius * d, corner: t.corner }];
        let lifted = self.press.as_ref().filter(|p| p.dragging).map(|p| p.id);
        for ((w, at), l) in whats.iter().zip(&rects).zip(&layouts_owned) {
            if at[2] < row_area[0] - gap || at[0] > row_area[2] + gap {
                continue;
            }
            let (at, l) = (*at, &l.at(*at));
            let region = match w {
                What::Card(it) => it.tint.as_deref(),
                What::Board(_) => None,
            };
            let hover = lifted.is_none() && pointer.is_some_and(|p| contains(at, p) && ui.top(p) == COVER);
            let paint = card::Paint { snap: f.snap, l, hover, tint: region, now: f.unix, tray: true, dated: false, chip: None };
            let faint = lifted == Some(w.id());
            if faint {
                out.push(Prim::Layer { clip: at, alpha: ghost.opacity, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] });
            }
            card::draw(&mut out, theme, w, &paint, d);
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
            && let Some(((w, at), l)) = whats.iter().zip(&rects).zip(&layouts_owned).find(|((w, _), _)| Some(w.id()) == lifted)
            && let l = &l.at(*at)
        {
            let (s, c) = ghost.lift.to_radians().sin_cos();
            let g = [at[0] + pr.grab[0], at[1] + pr.grab[1]];
            let (e, y) = (p[0] - (c * g[0] - s * g[1]), p[1] - (s * g[0] + c * g[1]));
            let m = 48.0 * d;
            let mut out = vec![Prim::Layer { clip: [at[0] - m, at[1] - m, at[2] + m, at[3] + m], alpha: 1.0, transform: [c, s, -s, c, e, y] }];
            card::draw(&mut out, theme, w, &card::Paint { snap: f.snap, l, hover: true, tint: None, now: f.unix, tray: true, dated: false, chip: None }, d);
            out.push(Prim::Unlayer);
            ui.prims(out);
        }
        self.motion.sweep() | held.is_some()
    }
}
