//! 书架（平铺真封面网格）：所有书默认直接封面朝前自动展开，多排居中折行站在柔和桌面影上，书底配单行书名；
//! 有封面图（PDF 首页 / EPUB 内嵌封面）时直接展示真封面并叠左侧装订圆脊细节，无封面图时回退温润布面排版封面；
//! 悬停轻浮上抬（不挤动邻书）、单击直接打开阅读、顶行右侧提供状态/分类筛选条、右键单本书弹出管理菜单。

use std::path::PathBuf;

use kb_domain::Id;
use kb_motion::Motion;
use kb_scene::draw::{Align, Paint, Prim, Rect};
use kb_theme::{ReadRule, Rgba, Theme};
use kb_ui::{Cursor, Event, Flags, Icon, Ui, geom::contains, id::Id as UiId};

use super::{
    data::{Book, BookStatus},
    shelf_menu::ShelfMenu,
};
use crate::{image_pick::Pick, ops::Request, overlays::{Effect, PageIn}, progress_row, transfer::Phase};

fn id(part: &str) -> UiId {
    UiId::new("read_shelf").part(part)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ShelfFilter {
    #[default]
    All,
    Reading,
    Finished,
    Category(String),
    Archived,
}

pub struct Shelf {
    /// 当前悬停轻抬的那本。
    hovered: Option<Id>,
    /// 左键按下时命中的那本（松手仍在同一本上即单击打开）。
    pressed_book: Option<Id>,
    /// 这一帧单击封面或右键"打开"触发要打开的书。
    opened: Option<Id>,
    /// 每本书此刻的上浮高度 [lift, 0, 0, 0]（逻辑像素）。
    motion: Motion<[f32; 4]>,
    /// 上一帧可见每本书的封面矩形（点哪本、悬停哪本、右键菜单锚点按它认）。
    rects: Vec<(Id, Rect)>,
    /// 当前书架筛选档与本帧画出的标签列表。
    filter: ShelfFilter,
    tabs: Vec<ShelfFilter>,
    /// 多排书架的垂直滚动偏移（物理像素）。
    scroll: f32,
    /// 右键管理菜单与行内输入框（改书名 / 设分类）。
    menu: ShelfMenu,
    /// 加书的选文件框（选完由 `take` 交出文件，ReadPage 发导入）。
    pick: Pick<Vec<PathBuf>>,
    /// 这一帧产生的写命令（改书名、改状态、设分类、删书）。
    pub requests: Vec<Request>,
    /// 导入那一行或删书提示，ReadPage 原样交给外壳。
    pub effects: Vec<Effect>,
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            hovered: None,
            pressed_book: None,
            opened: None,
            motion: Motion::default(),
            rects: Vec::new(),
            filter: ShelfFilter::All,
            tabs: Vec::new(),
            scroll: 0.0,
            menu: ShelfMenu::default(),
            pick: Pick::default(),
            requests: Vec::new(),
            effects: Vec::new(),
        }
    }
}

pub struct RowLayout {
    pub rects: Vec<Rect>,
    pub rows: Vec<(Vec<usize>, f32)>,
    pub max_scroll: f32,
}

/// 按固定封面宽与横向书距计算每行容纳的书籍下标。
pub fn group_rows(r: &ReadRule, area: Rect, count: usize, d: f32) -> Vec<Vec<usize>> {
    if count == 0 {
        return Vec::new();
    }
    let [cw, _, _, cgap, _, _] = r.cover_grid.map(|v| v * d);
    let usable = (area[2] - area[0] - r.head[0] * d * 2.0).max(cw);
    let per_row = (((usable + cgap) / (cw + cgap)).floor() as usize).max(1);
    (0..count).collect::<Vec<usize>>().chunks(per_row).map(|c| c.to_vec()).collect()
}

pub fn max_row_scroll(r: &ReadRule, area: Rect, top_y: f32, row_count: usize, d: f32) -> f32 {
    if row_count <= 1 {
        return 0.0;
    }
    let bottom_floor = top_y + r.row_top * d + (row_count - 1) as f32 * r.row_step * d;
    (bottom_floor + r.row_bottom * d - area[3]).max(0.0)
}

pub fn layout_rows(r: &ReadRule, area: Rect, top_y: f32, rows: Vec<Vec<usize>>, lifts: &[f32], scroll: f32, d: f32) -> RowLayout {
    if rows.is_empty() {
        return RowLayout { rects: Vec::new(), rows: Vec::new(), max_scroll: 0.0 };
    }
    let [cw, ch, _, cgap, _, _] = r.cover_grid.map(|v| v * d);
    let max_scroll = max_row_scroll(r, area, top_y, rows.len(), d);
    let s = scroll.clamp(0.0, max_scroll);
    let single = rows.len() == 1;
    let first_floor = if single {
        (area[1] + (area[3] - area[1]) * r.floor).max(top_y + r.row_top * d)
    } else {
        top_y + r.row_top * d - s
    };
    let step = r.row_step * d;
    let mut rects = vec![[0.0; 4]; lifts.len()];
    let mut placed_rows = Vec::with_capacity(rows.len());
    for (row_idx, row) in rows.into_iter().enumerate() {
        let floor = first_floor + row_idx as f32 * step;
        let row_total = cw * row.len() as f32 + cgap * row.len().saturating_sub(1) as f32;
        let mut x = (area[0] + area[2] - row_total) * 0.5;
        for &i in &row {
            let lift = lifts[i];
            rects[i] = [x, floor - ch - lift, x + cw, floor - lift];
            x += cw + cgap;
        }
        placed_rows.push((row, floor));
    }
    RowLayout { rects, rows: placed_rows, max_scroll }
}

fn filter_tabs(cats: &[String], has_archived: bool) -> Vec<(ShelfFilter, String)> {
    let mut tabs = vec![
        (ShelfFilter::All, "全部".into()),
        (ShelfFilter::Reading, "在读".into()),
        (ShelfFilter::Finished, "已读".into()),
    ];
    for c in cats {
        tabs.push((ShelfFilter::Category(c.clone()), c.clone()));
    }
    if has_archived {
        tabs.push((ShelfFilter::Archived, "归档".into()));
    }
    tabs
}

fn matches_filter(b: &Book, f: &ShelfFilter) -> bool {
    match f {
        ShelfFilter::All => b.status != BookStatus::Archived,
        ShelfFilter::Reading => b.status == BookStatus::Reading,
        ShelfFilter::Finished => b.status == BookStatus::Finished,
        ShelfFilter::Category(c) => b.status != BookStatus::Archived && b.category.as_deref() == Some(c.as_str()),
        ShelfFilter::Archived => b.status == BookStatus::Archived,
    }
}

impl Shelf {
    pub fn escape(&mut self) -> bool {
        self.menu.escape()
    }

    pub fn blur(&mut self) {
        self.menu.blur();
        self.pressed_book = None;
    }

    #[cfg(feature = "shots")]
    pub fn menu_rect(&self) -> Option<Rect> {
        self.menu.menu_rect()
    }

    #[cfg(feature = "shots")]
    pub fn book_rect(&self, book: Id) -> Option<Rect> {
        self.rects.iter().find(|&&(id, _)| id == book).map(|&(_, r)| r)
    }

    /// 摆、画平铺封面书架；返回还要不要接着画。progress：每本书的阅读进度（0..=1）；covers：是否已取到首页真封面可贴图。
    pub fn frame(&mut self, ui: &mut Ui, f: &PageIn, books: &[Book], progress: &[f32], covers: &[bool]) -> bool {
        let (r, d, theme) = (&f.theme.ui.read, f.dpr, f.theme);
        self.motion.reduced = f.reduced;
        let hover_tr = theme.transition("hover");

        let cats = super::data::categories(books);
        let has_archived = books.iter().any(|b| b.status == BookStatus::Archived);
        match &self.filter {
            ShelfFilter::Archived if !has_archived => {
                self.filter = ShelfFilter::All;
                self.scroll = 0.0;
            }
            ShelfFilter::Category(c) if !cats.contains(c) => {
                self.filter = ShelfFilter::All;
                self.scroll = 0.0;
            }
            _ => {}
        }

        // 顶行与下方封面网格共用同一居中版心宽度，宽屏下标题与筛选条严丝合缝对齐书列两侧。
        let [cw, _, _, cgap, _, _] = r.cover_grid.map(|v| v * d);
        let usable = (f.area[2] - f.area[0] - r.head[0] * d * 2.0).max(cw);
        let cols = (((usable + cgap) / (cw + cgap)).floor() as usize).max(1);
        let col_w = cw * cols as f32 + cgap * cols.saturating_sub(1) as f32;
        let left_edge = (f.area[0] + r.head[0] * d).max((f.area[0] + f.area[2] - col_w) * 0.5);
        let right_edge = (f.area[2] - r.head[0] * d).min(left_edge + col_w);

        let head = theme.ui_style("read_head", &[]);
        let (hx, hy, [hw, hh]) = (left_edge, f.area[1] + r.head[1] * d, head.size.map(|v| v * d));
        ui.label([hx, hy, hx + hw, hy + hh], &r.title, "read_head");
        let tx = hx + (head.title.size * r.title.chars().count() as f32 + r.tool_gap) * d;
        let [bw, bh] = theme.ui_style("read_open", &[]).size.map(|v| v * d);
        let bx = tx;
        ui.button_as(id("add"), [bx, hy, bx + bw, hy + bh], Some(Icon::Plus), &r.add, "read_open", Flags::default());

        self.tabs.clear();
        if !books.is_empty() {
            let tabs = filter_tabs(&cats, has_archived);
            let tray = theme.ui_style("segmented", &[]);
            let item = theme.ui_style("segmented_item", &[]);
            let seg_h = tray.size[1] * d;
            let right = right_edge;
            let min_left = bx + bw + r.tool_gap * d;
            let natural: f32 = tray.padding * d * 2.0 + tabs.iter().map(|(_, label)| ui.text_width("segmented_item", label) + item.padding * d * 2.0).sum::<f32>();
            let bar_w = natural.min((right - min_left).max(0.0));
            if bar_w > 0.0 {
                let current = tabs.iter().position(|(flt, _)| flt == &self.filter).unwrap_or(0);
                let labels: Vec<&str> = tabs.iter().map(|(_, s)| s.as_str()).collect();
                let dots = vec![""; labels.len()];
                ui.segmented_dotted(id("filter"), [right - bar_w, hy, right, hy + seg_h], &labels, current, &dots);
            }
            self.tabs = tabs.into_iter().map(|(flt, _)| flt).collect();
        }

        let mut top_y = hy + hh.max(bh);
        if *f.import != Phase::Idle {
            let row = theme.ui_style("import_row", &[]).size[1] * d;
            let rect = [hx, hy + hh, right_edge, hy + hh + row];
            progress_row::frame(ui, rect, &progress_row::In { theme, d, phase: f.import, verb: "导入", go: id("import-go"), stop: id("import-stop"), right: false });
            top_y = (hy + hh + row).max(top_y);
        }
        top_y += r.tool_gap * d;

        let visible: Vec<usize> = books.iter().enumerate().filter(|(_, b)| matches_filter(b, &self.filter)).map(|(i, _)| i).collect();
        let rows = group_rows(r, f.area, visible.len(), d);
        let multi_row = rows.len() > 1;
        let clip_rect = [f.area[0], top_y, f.area[2], f.area[3]];

        let active_pointer = (!self.menu.is_open() && !self.menu.editing())
            .then_some(f.input.pointer)
            .flatten()
            .filter(|&p| ui.top(p) == crate::layers::COVER);

        if f.input.wheel != 0.0 && !self.menu.is_open() && !self.menu.editing() && active_pointer.is_some_and(|p| contains(f.area, p)) {
            let max_s = max_row_scroll(r, f.area, top_y, rows.len(), d);
            self.scroll = (self.scroll + f.input.wheel).clamp(0.0, max_s);
        } else if !multi_row {
            self.scroll = 0.0;
        }

        let over = active_pointer
            .filter(|&p| !multi_row || contains(clip_rect, p))
            .and_then(|p| self.rects.iter().find(|(_, rc)| contains(*rc, p)).map(|(bid, _)| *bid));
        self.hovered = over.filter(|bid| visible.iter().any(|&i| books[i].id == *bid));

        let hover_lift = r.cover_grid[4];
        let mut lifts = Vec::with_capacity(visible.len());
        for &i in &visible {
            let b = &books[i];
            let target = [if self.hovered == Some(b.id) { hover_lift } else { 0.0 }, 0.0, 0.0, 0.0];
            let [lift, ..] = self.motion.drive(b.id.0 as u64, target, hover_tr, f.now);
            lifts.push(lift * d);
        }

        let laid = layout_rows(r, f.area, top_y, rows, &lifts, self.scroll, d);
        self.scroll = self.scroll.clamp(0.0, laid.max_scroll);
        self.rects = visible.iter().map(|&i| books[i].id).zip(laid.rects.iter().copied()).collect();

        if books.is_empty() {
            let (w, h) = (r.slot[0] * d, r.slot[1] * d);
            let cx = (f.area[0] + f.area[2]) * 0.5;
            let floor = f.area[1] + (f.area[3] - f.area[1]) * r.floor;
            let slot = [cx - w * 0.5, floor - h, cx + w * 0.5, floor];
            ui.cursor_over(slot, Cursor::Hand);
            ui.surface(id("slot"), slot, "read_slot");
            if f.input.released && active_pointer.is_some_and(|p| contains(slot, p)) {
                self.pick_books();
            }
        }

        let draw_shelf = |ui: &mut Ui| {
            let fl = theme.ui_style("read_floor", &[]);
            let fh = fl.size[1] * d;
            let q = fh * 0.5 * 0.5;
            for (row, floor_y) in &laid.rows {
                if let (Some(&first), Some(&last)) = (row.first(), row.last()) {
                    let (a, z) = (laid.rects[first], laid.rects[last]);
                    ui.prims([Prim::Shadow { rect: [a[0] - fh, floor_y - q, z[2] + fh, floor_y + q], radius: fh * 0.5, blur: fh, color: fl.fill.0 }]);
                }
                for &vi in row {
                    let orig = visible[vi];
                    let Some(&bg) = r.spines.get(orig % r.spines.len().max(1)) else { break };
                    let rc = laid.rects[vi];
                    let prog = progress.get(orig).copied().unwrap_or(0.0);
                    paint(ui, theme, &books[orig], rc, *floor_y, bg, covers[orig], prog, d);
                    if !multi_row {
                        ui.cursor_over(rc, Cursor::Hand);
                    } else if rc[3] > clip_rect[1] && rc[1] < clip_rect[3] {
                        ui.cursor_over([rc[0], rc[1].max(clip_rect[1]), rc[2], rc[3].min(clip_rect[3])], Cursor::Hand);
                    }
                }
            }
        };
        if multi_row {
            ui.clipped(clip_rect, 0.0, draw_shelf);
        } else {
            draw_shelf(ui);
        }

        ui.claim(f.area);

        if f.input.context
            && let (Some(bid), Some(p)) = (over, active_pointer)
            && let Some(book) = books.iter().find(|b| b.id == bid)
            && let Some(&(_, rc)) = self.rects.iter().find(|&&(id, _)| id == bid)
        {
            self.pressed_book = None;
            self.menu.open(p, book, rc);
        } else {
            if f.input.pressed {
                self.pressed_book = over;
            }
            if f.input.released {
                if let Some(bid) = self.pressed_book.take()
                    && over == Some(bid)
                {
                    self.opened = Some(bid);
                }
            }
        }

        self.menu.frame(ui, theme, d, f.area, &self.rects);
        self.motion.sweep()
    }

    /// 开选书框（支持 PDF 与 EPUB）。
    fn pick_books(&mut self) {
        self.pick.start(|d| d.add_filter("书籍", &["pdf", "epub"]).pick_files().unwrap_or_default());
    }

    /// 选完的书：交给 ReadPage 发导入（导入建书卡，书架从快照里读它）。
    pub fn take(&mut self) -> Option<Vec<PathBuf>> {
        self.pick.take().filter(|f| !f.is_empty())
    }

    /// 加书钮、筛选条、右键菜单与单击封面的处理；要打开书返回 Some(id)。
    pub fn handle(&mut self, events: &[Event], books: &[Book], import: &Phase) -> Option<Id> {
        if let Some(bid) = self.menu.handle(events, books, &mut self.requests, &mut self.effects) {
            self.opened = Some(bid);
        }
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("add") => self.pick_books(),
                Event::Picked(i, k) if i == id("filter") => {
                    if let Some(next) = self.tabs.get(k).cloned()
                        && next != self.filter
                    {
                        self.filter = next;
                        self.scroll = 0.0;
                        self.hovered = None;
                        self.pressed_book = None;
                    }
                }
                _ => {}
            }
        }
        self.effects.extend(progress_row::clicks(events, import, id("import-go"), id("import-stop")));
        self.opened.take()
    }

    pub fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        self.menu.field(ctx, f, &mut self.requests);
    }
}

/// 画一本正面展开的书：立体卡片阴影 + 左侧装订圆脊色带 + 真封面图（或布面排版书名）+ 纸边细描线 + 书底居中单行书名。
#[allow(clippy::too_many_arguments)]
fn paint(ui: &mut Ui, theme: &Theme, b: &Book, rc: Rect, floor_y: f32, bg: Rgba, has_cover: bool, prog: f32, d: f32) {
    let r = &theme.ui.read;
    let card_style = crate::paint::style(theme, &["read_book_card"], None);
    let radius = card_style.radius * d;
    let edge = r.cover_grid[2] * d;
    let half = rc[0] + edge * 0.5;
    let band = |x0: f32, x1: f32, from: [f32; 4], to: [f32; 4]| Prim::Area {
        rings: vec![vec![[x0, rc[1]], [x1, rc[1]], [x1, rc[3]], [x0, rc[3]]]],
        paint: Paint::Linear { from: [x0, rc[1]], to: [x1, rc[1]], stops: [(0.0, from), (1.0, to)] },
    };
    let (white, black) = ([1.0, 1.0, 1.0, r.round[0]], [0.0, 0.0, 0.0, r.round[1]]);
    let tone = if bg.is_light() { "dark" } else { "light" };

    let mut items = Vec::new();
    // 纸面两层立体阴影与底面
    crate::paint::sheet(&mut items, rc, &card_style, d);
    items.push(Prim::Clip { rect: rc, radius, corner: card_style.corner });
    if has_cover {
        // 左侧装订书脊条 + 右侧完整真封面
        items.push(Prim::Fill { rect: [rc[0], rc[1], rc[0] + edge, rc[3]], radius: 0.0, corner: 1.0, color: bg.0 });
        let cover_rc = [rc[0] + edge, rc[1], rc[2], rc[3]];
        items.push(Prim::Image { rect: cover_rc, src: crate::books::page_src(&b.id.to_string(), 0, kb_reader::Tile::WHOLE), alpha: 1.0 });
        items.push(band(rc[0], half, white, [1.0, 1.0, 1.0, 0.0]));
        items.push(band(half, rc[0] + edge, [0.0, 0.0, 0.0, 0.0], black));
    } else {
        // 无内嵌封面：整面温润布色 + 装订折痕 + 封面字样
        items.push(Prim::Fill { rect: rc, radius: 0.0, corner: 1.0, color: bg.0 });
        items.push(band(rc[0], half, white, [1.0, 1.0, 1.0, 0.0]));
        items.push(band(half, rc[0] + edge, [0.0, 0.0, 0.0, 0.0], black));
    }
    if prog > 0.0 {
        let bar_h = 2.0 * d;
        let bar_r = bar_h * 0.5;
        let tx0 = rc[0] + edge + radius;
        let tx1 = rc[2] - radius;
        if tx1 > tx0 + bar_h {
            let ty1 = rc[3] - bar_h;
            let ty0 = ty1 - bar_h;
            let track_color = if !has_cover && !bg.is_light() {
                white
            } else {
                theme.ui_style("import_track", &[]).fill.0
            };
            let part = format!("read_cover_{tone}");
            let fill_color = if !has_cover {
                theme.ui_style(&part, &[]).title.color.alpha(r.mark_line[1])
            } else {
                theme.ui_style("import_bar", &[]).fill.alpha(r.mark_line[1])
            };
            let fill_w = ((tx1 - tx0) * prog.clamp(0.0, 1.0)).max(bar_h).min(tx1 - tx0);
            items.push(Prim::Fill { rect: [tx0, ty0, tx1, ty1], radius: bar_r, corner: 1.0, color: track_color });
            items.push(Prim::Fill { rect: [tx0, ty0, tx0 + fill_w, ty1], radius: bar_r, corner: 1.0, color: fill_color });
        }
    }
    items.push(Prim::Unclip);
    crate::paint::outline(&mut items, theme, rc, &card_style, d);
    ui.prims(items);

    if !has_cover {
        let part = format!("read_cover_{tone}");
        let s = theme.ui_style(&part, &[]);
        let p = s.padding * d;
        let (name, fade) = theme.shown_title(&b.title);
        ui.label_faded([rc[0] + edge, rc[1] + p, rc[2], rc[3] - p], name, &part, fade);
    }

    // 书底单行书名签（锚定在层架基准线下方，悬停上浮时标题线依然稳齐）
    let cap = theme.ui_style("read_caption", &[]);
    let cap_y = floor_y + r.cover_grid[5] * d;
    let cap_w = rc[2] - rc[0];
    let mut cap_items = Vec::new();
    crate::paint::title(&mut cap_items, theme, [rc[0], cap_y], cap_w, &b.title, &cap.title, d, Align::Center);
    ui.prims(cap_items);
}
