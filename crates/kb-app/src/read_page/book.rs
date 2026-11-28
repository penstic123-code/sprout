//! 阅读页（design/reading.md 第 2、4 节，ui-redesign.md「阅读规矩」）：沉浸，书在左（一半）或铺满；一页一张纸竖着叠、不歪，
//! 缩放 = 整页等比放大。在字上拖 = 选字（不切模式），松手后选区末尾一枚方钮"摘"，点它或回车 = 命令 `excerpt`
//! （放进这本书的读书白板）。摘过的字下面一笔朱红细线（几何线、首尾收细，不走画笔），框过的区域四角朱红裁切线。
//! 回跳（`goto`）：书滚到那一页、标记落在视野上三分之一，那一笔从头写到尾（[motion] excerpt_flash）。
//! 摆放只有 `column`、`pages` 两处（纯函数）；页面坐标（PDF 用户空间，点，原点左下）和屏幕的换算只在 `to_screen` / `to_page`。

use kb_ui::geom::contains;
use std::collections::{HashMap, HashSet};

use kb_domain::{Id, Snapshot, page_anchor::{At, PageAnchor}};
use kb_motion::Motion;
use kb_reader::{TextLayer, Tile};
use kb_scene::draw::{Prim, Rect};
use kb_theme::ReadRule;
use kb_ui::{Event, Flags, Icon, Key, Ui, id::Id as UiId};
use serde_json::json;

use super::{Book, data::Mark};
use crate::{
    layers::PAGE,
    measure::Measure,
    ops::Request,
    overlays::PageIn,
    page_shell,
    pop_menu::{PopMenu, Row, column as menu_column},
};

/// 摘录的 `quote` 在选中文字前后各多带几个字（书换版本时按原文找回位置，reading.md 第 3 节）。
const CONTEXT: usize = 20;

/// 右侧配哪块白板（读书专属白板 / 主白板 / 其它任意白板或子白板）。
#[derive(Clone, PartialEq, Eq)]
pub enum BoardTarget {
    Book,
    Main,
    Board { id: Id, name: String },
}

impl BoardTarget {
    pub fn label(&self) -> &str {
        match self {
            BoardTarget::Book => "本书白板",
            BoardTarget::Main => "主白板",
            BoardTarget::Board { name, .. } => name.as_str(),
        }
    }
}

fn id(part: &str) -> UiId {
    UiId::new("read_book").part(part)
}

/// 书占的那块（屏幕像素）：一半 = 窗口左边 split 宽，铺满 = 整窗。
pub fn column(r: &ReadRule, win: [f32; 2], full: bool) -> Rect {
    [0.0, 0.0, if full { win[0] } else { win[0] * r.split }, win[1]]
}

/// 每页没滚动时的屏幕矩形：纸宽 = min(一半 page_w / 铺满 fill_w, 那块宽 − 2·side) × 缩放，在那块里水平居中；
/// 第一页顶离窗口 top，纸距 page_gap，纸高按页的长宽比。sizes：每页尺寸（点）。
pub fn pages(r: &ReadRule, area: Rect, sizes: &[[f32; 2]], zoom: f32, full: bool, d: f32) -> Vec<Rect> {
    let width = ((if full { r.fill_w } else { r.page_w }) * d).min(area[2] - area[0] - 2.0 * r.side * d) * zoom;
    let x = (area[0] + area[2] - width) / 2.0;
    let mut y = r.top * d;
    sizes
        .iter()
        .map(|s| {
            let h = width * s[1] / s[0];
            let rect = [x, y, x + width, y + h];
            y += h + r.page_gap * d;
            rect
        })
        .collect()
}

/// 页面坐标 → 屏幕：rc 是这页纸的屏幕矩形，size 是页尺寸（点）。离屏截图也按它算拖选的起止点。
pub fn to_screen(rc: Rect, size: [f32; 2], p: [f32; 2]) -> [f32; 2] {
    let s = (rc[2] - rc[0]) / size[0];
    [rc[0] + p[0] * s, rc[1] + (size[1] - p[1]) * s]
}

fn to_page(rc: Rect, size: [f32; 2], q: [f32; 2]) -> [f32; 2] {
    let s = (rc[2] - rc[0]) / size[0];
    [(q[0] - rc[0]) / s, size[1] - (q[1] - rc[1]) / s]
}

/// 页面上的矩形 [左, 下, 宽, 高] → 屏幕矩形。
fn rect_on(rc: Rect, size: [f32; 2], r: [f32; 4]) -> Rect {
    let [x0, y0] = to_screen(rc, size, [r[0], r[1] + r[3]]);
    let [x1, y1] = to_screen(rc, size, [r[0] + r[2], r[1]]);
    [x0, y0, x1, y1]
}

/// 阅读页正下方悬浮工具栏的工具：选字、框选摘录、荧光笔、画笔、橡皮擦。
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReadTool {
    Select,
    Crop,
    Highlighter,
    Pen,
    Eraser,
}

/// 正下方悬浮阅读工具栏的按钮个数：选字、框选、荧光笔、画笔、橡皮擦。
const DOCK_TOOLS: usize = 5;

/// 页上手绘/荧光笔批注（存 PDF 页面坐标，随滚动和缩放保持对齐；持久化走 `draw` / `erase` 命令与 `PageAnchor::Pdf`）。
#[derive(Clone)]
struct InkStroke {
    page: u32,
    highlighter: bool,
    points: Vec<[f32; 2]>,
}

/// 正在拖的选区：在第几页、从页面上哪一点起、按下时的屏幕位置、拖的是哪种工具。
struct Drag {
    page: u32,
    from: [f32; 2],
    start: [f32; 2],
    tool: ReadTool,
}

/// 选中的字或框选区域：页、行/区域矩形（页面坐标）、文字、带前后文的原文。
struct Sel {
    page: u32,
    rects: Vec<[f32; 4]>,
    text: String,
    quote: String,
}

pub struct Reading {
    pub book: Book,
    pub full: bool,
    /// 当前阅读工具（正下方悬浮工具栏切换）。
    tool: ReadTool,
    /// 正在画的那一笔，以及松手后等待新快照到达前的乐观笔迹队列（支持连续快速落笔而不互相覆盖或闪烁）。
    live_stroke: Option<InkStroke>,
    pending_draw: Vec<(u64, InkStroke)>,
    /// 橡皮擦本次拖动扫中的持久化笔迹，以及松手等待新快照到达前的乐观隐藏队列。
    erasing: HashSet<Id>,
    pending_erase: Vec<(u64, HashSet<Id>)>,
    /// 正下方悬浮工具栏的矩形（按在条上不算在书页上画）。
    dock_rect: Option<Rect>,
    /// 右侧白板选择：本书专属白板 / 主白板 / 任意子白板。
    pub target: BoardTarget,
    board_btn: Rect,
    board_menu: PopMenu<BoardTarget, ()>,
    zoom: usize,
    /// 往下翻了多少（屏幕像素）。
    scroll: f32,
    /// 书占的那块：一半 ↔ 铺满只在这里过渡。
    area: Motion<[f32; 4]>,
    drag: Option<Drag>,
    sel: Option<Sel>,
    /// 上一帧"摘录"/"批注"钮的矩形（按在上面不算重新选字）。
    take: Option<Rect>,
    note: Option<Rect>,
    /// 回跳：等页尺寸到了再滚过去；那一笔重写一遍。
    goto: Option<(u32, Vec<[f32; 4]>)>,
    flash: Option<Id>,
    flashing: Motion<f32>,
    measure: Measure,
}

/// 这一帧画完的结果：还要不要接着画、看得见的页（要文字层）、本帧产生的持久化请求（回车摘录 / 批注笔迹 / 橡皮擦）。
pub struct Drawn {
    pub busy: bool,
    pub visible: Vec<u32>,
    pub requests: Vec<Request>,
}

/// 顶栏 / 工具栏点击结果：回书架、摘录请求（以及是否立即打开批注）、切换右侧白板。
pub struct Handled {
    pub back: bool,
    pub excerpt: Option<(Request, bool)>,
    pub board: Option<BoardTarget>,
}

impl Reading {
    pub fn new(book: Book) -> Self {
        Self {
            book,
            full: false,
            tool: ReadTool::Select,
            live_stroke: None,
            pending_draw: Vec::new(),
            erasing: HashSet::new(),
            pending_erase: Vec::new(),
            dock_rect: None,
            target: BoardTarget::Book,
            board_btn: [0.0; 4],
            board_menu: PopMenu::new("read_board_menu"),
            zoom: 0,
            scroll: 0.0,
            area: Motion::default(),
            drag: None,
            sel: None,
            take: None,
            note: None,
            goto: None,
            flash: None,
            flashing: Motion::default(),
            measure: Measure::default(),
        }
    }

    /// 阅读页里的分层 Esc：先关右侧白板菜单 → 再清选区 → 再把荧光笔/画笔/橡皮擦/框选退回选字 → 返回 false 表示可以退回书架。
    pub fn escape(&mut self) -> bool {
        if self.board_menu.close() {
            return true;
        }
        if self.sel.is_some() {
            self.sel = None;
            self.drag = None;
            return true;
        }
        if self.tool != ReadTool::Select {
            self.tool = ReadTool::Select;
            self.live_stroke = None;
            self.erasing.clear();
            self.drag = None;
            return true;
        }
        false
    }

    /// 回跳到这张摘录：滚到那一页、那几个矩形，标记重写一遍。
    pub fn goto(&mut self, node: Id, page: u32, rects: Vec<[f32; 4]>) {
        self.goto = Some((page, rects));
        self.flash = Some(node);
        self.flashing = Motion::default();
    }

    /// 选区摘成一张卡：放到当前选定的目标白板（本书白板 / 主白板 / 其它子白板）。
    fn excerpt(&mut self, snap: &kb_domain::Snapshot) -> Option<Request> {
        let s = self.sel.take()?;
        let mut args = json!({ "book": self.book.id.to_string(), "page": s.page + 1, "rects": s.rects, "quote": s.quote, "text": s.text });
        match &self.target {
            BoardTarget::Book => {
                args["board"] = json!(self.book.title);
            }
            BoardTarget::Main => {
                args["board"] = json!("main");
            }
            BoardTarget::Board { id, name } => match kb_domain::board::space(snap, *id) {
                Some((kb_domain::board::Space::Root(r), _)) => {
                    args["board"] = json!(r);
                }
                Some((kb_domain::board::Space::Frame { region, frame }, _)) => {
                    args["board"] = json!(region);
                    args["parent"] = json!(frame);
                }
                None => {
                    args["board"] = json!(name);
                }
            },
        }
        Some(Request::Act("excerpt", args))
    }

    /// 画这一帧（PAGE 层）。sizes：每页尺寸（还没打开是空）；layers：取回来的文字层；marks：书上的摘录标记。
    pub fn frame(&mut self, ui: &mut Ui, f: &PageIn, sizes: &[[f32; 2]], layers: &HashMap<u32, TextLayer>, marks: &[Mark]) -> Drawn {
        let (r, d, theme) = (&f.theme.ui.read, f.dpr, f.theme);
        self.area.reduced = f.reduced;
        self.flashing.reduced = f.reduced;
        let area = self.area.drive(0, column(r, f.win, self.full), theme.transition("read_half"), f.now);
        let zoom = r.zoom[self.zoom % r.zoom.len()];
        let laid = pages(r, area, sizes, zoom, self.full, d);
        let height = laid.last().map_or(0.0, |l| l[3] + r.top * d);
        let most = (height - f.win[1]).max(0.0);
        // 回跳：那几个矩形的顶落在视野上三分之一。
        if let Some((page, rects)) = self.goto.take_if(|(p, _)| (*p as usize) < laid.len()) {
            let k = page as usize;
            let top = rects.iter().map(|x| rect_on(laid[k], sizes[k], *x)[1]).fold(f32::INFINITY, f32::min);
            let top = if top.is_finite() { top } else { laid[k][1] };
            self.scroll = top - f.win[1] / 3.0;
        }
        let over = f.input.pointer.filter(|&p| contains(area, p) && ui.top(p) == PAGE);
        if over.is_some() {
            self.scroll += f.input.wheel;
        }
        self.scroll = self.scroll.clamp(0.0, most);
        let shown: Vec<Rect> = laid.iter().map(|l| [l[0], l[1] - self.scroll, l[2], l[3] - self.scroll]).collect();
        let visible: Vec<u32> = (0..shown.len() as u32).filter(|&k| shown[k as usize][3] > 0.0 && shown[k as usize][1] < f.win[1]).collect();

        self.pending_draw.retain(|(rev, _)| *rev == f.snap.rev);
        self.pending_erase.retain(|(rev, _)| *rev == f.snap.rev);
        let mut requests = Vec::new();
        // 书页交互：按工具栏、顶栏、动作钮都不触发书页拖动；按工具分别处理选字、框选、荧光笔、画笔、橡皮擦。
        let on_action = |p: [f32; 2]| {
            self.take.is_some_and(|t| contains(t, p))
                || self.note.is_some_and(|n| contains(n, p))
                || self.dock_rect.is_some_and(|dk| contains(dk, p))
        };
        let page_at = |p: [f32; 2]| visible.iter().copied().find(|&k| contains(shown[k as usize], p));
        let top_bar_h = (r.top * r.top_bar_ratio) * d;
        if f.input.pressed
            && let Some(p) = over
        {
            if self.board_menu.eat(p) {
                // 菜单吃掉这一下
            } else if p[1] > top_bar_h && !on_action(p) {
                self.sel = None;
                self.live_stroke = None;
                self.erasing.clear();
                if let Some(k) = page_at(p) {
                    let from = to_page(shown[k as usize], sizes[k as usize], p);
                    match self.tool {
                        ReadTool::Highlighter | ReadTool::Pen => {
                            self.live_stroke = Some(InkStroke { page: k, highlighter: self.tool == ReadTool::Highlighter, points: vec![from] });
                            self.drag = Some(Drag { page: k, from, start: p, tool: self.tool });
                        }
                        ReadTool::Eraser => {
                            hit_pdf_strokes(f.snap, self.book.id, k, from, r.eraser_pt, &mut self.erasing);
                            self.drag = Some(Drag { page: k, from, start: p, tool: ReadTool::Eraser });
                        }
                        ReadTool::Crop => {
                            self.drag = Some(Drag { page: k, from, start: p, tool: ReadTool::Crop });
                        }
                        ReadTool::Select => {
                            let on_text = layers.get(&k).and_then(|l| kb_reader::hit(l, from, r.slop)).is_some();
                            let tool = if on_text { ReadTool::Select } else { ReadTool::Crop };
                            self.drag = Some(Drag { page: k, from, start: p, tool });
                        }
                    }
                }
            }
        }
        if let (Some(g), Some(p)) = (&self.drag, f.input.pointer.filter(|_| f.input.down)) {
            let k = g.page as usize;
            if k < shown.len() {
                let to = to_page(shown[k], sizes[k], p);
                match g.tool {
                    ReadTool::Highlighter | ReadTool::Pen => {
                        if let Some(st) = self.live_stroke.as_mut()
                            && st.points.last().is_none_or(|last| (last[0] - to[0]).hypot(last[1] - to[1]) > r.ink_step)
                        {
                            st.points.push(to);
                        }
                    }
                    ReadTool::Eraser => {
                        hit_pdf_strokes(f.snap, self.book.id, g.page, to, r.eraser_pt, &mut self.erasing);
                    }
                    ReadTool::Crop => {
                        let far = (p[0] - g.start[0]).hypot(p[1] - g.start[1]) > r.drag * d;
                        if far {
                            let x0 = g.from[0].min(to[0]).clamp(0.0, sizes[k][0]);
                            let y0 = g.from[1].min(to[1]).clamp(0.0, sizes[k][1]);
                            let x1 = g.from[0].max(to[0]).clamp(0.0, sizes[k][0]);
                            let y1 = g.from[1].max(to[1]).clamp(0.0, sizes[k][1]);
                            if x1 - x0 > r.crop_min && y1 - y0 > r.crop_min {
                                let label = format!("第 {} 页框选摘录", g.page + 1);
                                self.sel = Some(Sel { page: g.page, rects: vec![[x0, y0, x1 - x0, y1 - y0]], text: label.clone(), quote: label });
                            }
                        }
                    }
                    ReadTool::Select => {
                        let far = (p[0] - g.start[0]).hypot(p[1] - g.start[1]) > r.drag * d;
                        if far && let Some(layer) = layers.get(&g.page) {
                            self.sel = kb_reader::span(layer, g.from, to).map(|range| {
                                let wide = range.start.saturating_sub(CONTEXT)..(range.end + CONTEXT).min(layer.chars.len());
                                Sel { page: g.page, rects: kb_reader::rects(layer, range.clone()), text: kb_reader::quote(layer, range).trim().to_string(), quote: kb_reader::quote(layer, wide) }
                            });
                        }
                    }
                }
            }
        }
        if f.input.released {
            if let Some(st) = self.live_stroke.take()
                && st.points.len() >= 2
            {
                let brush = if st.highlighter { "highlighter" } else { "pen" };
                let pts: Vec<[f64; 3]> = st.points.iter().map(|p| [f64::from(p[0]), f64::from(p[1]), 1.0]).collect();
                let anchor = PageAnchor { note: self.book.id, at: At::Pdf { page: st.page }, home: [0.0, 0.0] };
                requests.push(Request::Draw(json!({ "brush": brush, "points": pts, "page": anchor })));
                self.pending_draw.push((f.snap.rev, st));
            }
            if !self.erasing.is_empty() {
                let ids: HashSet<Id> = std::mem::take(&mut self.erasing);
                let mut list: Vec<Id> = ids.iter().copied().collect();
                list.sort();
                requests.push(Request::Erase(list));
                self.pending_erase.push((f.snap.rev, ids));
            }
            self.drag = None;
        }
        if f.input.key(Key::Enter)
            && let Some(req) = self.excerpt(f.snap)
        {
            requests.push(req);
        }

        // 回跳的那一笔写到哪了（0 → 1）。
        let flash = self.flash.map(|n| (n, self.flashing.drive_from(0, 0.0, 1.0, theme.transition("excerpt_flash"), f.now)));
        let take = self.sel.as_ref().and_then(|s| s.rects.last().map(|x| (s.page as usize, *x))).filter(|(k, _)| *k < shown.len()).map(|(k, x)| {
            let e = rect_on(shown[k], sizes[k], x);
            let [w, h] = theme.ui_style("square_button", &[]).size.map(|v| v * d);
            // 贴纸的右边、和选区最后一行齐：不压字。
            let (x1, mid) = ((shown[k][2] - r.take_gap * d).min(area[2] - r.take_gap * d), (e[1] + e[3]) / 2.0);
            [x1 - w, mid - h / 2.0, x1, mid + h / 2.0]
        });
        let note = take.map(|t| {
            let gap = r.tool_gap * d;
            let h = t[3] - t[1];
            [t[0], t[3] + gap, t[2], t[3] + gap + h]
        });
        self.take = take;
        self.note = note;
        let window = [0.0, 0.0, f.win[0], f.win[1]];
        let desk = theme.global.background.0;
        let paper_st = theme.ui_style("page_paper", &[]);
        // 荧光笔与画笔的颜色取自主题色板（sun 暖黄荧光笔、vermilion/mark 朱红画笔）。
        let hl_color = theme.family("sun").and_then(|fam| fam.get("solid")).unwrap_or(r.mark).alpha(r.hl_alpha[0]);
        let pen_color = r.mark.0;
        let hidden_erase = |id: &Id| self.erasing.contains(id) || self.pending_erase.iter().any(|(_, set)| set.contains(id));
        ui.prims([Prim::Fill { rect: area, radius: 0.0, corner: 1.0, color: desk }, Prim::Clip { rect: area, radius: 0.0, corner: 1.0 }]);
        let src_id = self.book.id.to_string();
        for &k in &visible {
            let (rc, size) = (shown[k as usize], sizes[k as usize]);
            ui.surface(id("paper").child(k as usize), rc, "page_paper");
            // 裁进纸面圆角里，避免 PDF 位图的直角顶出纸边形成怪异边框。
            ui.prims([
                Prim::Clip { rect: rc, radius: paper_st.radius * d, corner: paper_st.corner },
                Prim::Image { rect: rc, src: crate::books::page_src(&src_id, k, Tile::WHOLE), alpha: 1.0 },
                Prim::Unclip,
            ]);
            let mut items = Vec::new();
            for m in marks.iter().filter(|m| m.page == k) {
                let screen: Vec<Rect> = m.rects.iter().map(|x| rect_on(rc, size, *x)).collect();
                let p = flash.filter(|(n, _)| *n == m.node).map_or(1.0, |(_, p)| p);
                if m.framed {
                    screen.iter().for_each(|s| crops(&mut items, r, *s, d));
                } else {
                    underline(&mut items, r, &screen, p, d);
                }
            }
            let scale = (rc[2] - rc[0]) / size[0];
            let style_of = |is_hl: bool| {
                if is_hl {
                    (hl_color, (r.hl_width[0] * scale).max(r.hl_width[1] * d))
                } else {
                    (pen_color, (r.pen_width[0] * scale).max(r.pen_width[1] * d))
                }
            };
            for st in f.snap.strokes.values().filter(|s| {
                !hidden_erase(&s.id)
                    && s.points.len() >= 2
                    && s.page.as_ref().is_some_and(|p| p.note == self.book.id && p.at == At::Pdf { page: k })
            }) {
                let pts: Vec<[f32; 2]> = st.points.iter().map(|pt| to_screen(rc, size, [pt[0] as f32, pt[1] as f32])).collect();
                let (color, width) = style_of(st.tool == "highlighter");
                items.push(Prim::Line { points: pts, color, width });
            }
            for st in self.pending_draw.iter().map(|(_, s)| s).chain(self.live_stroke.as_ref()).filter(|s| s.page == k && s.points.len() >= 2) {
                let pts: Vec<[f32; 2]> = st.points.iter().map(|pt| to_screen(rc, size, *pt)).collect();
                let (color, width) = style_of(st.highlighter);
                items.push(Prim::Line { points: pts, color, width });
            }
            if let Some(s) = self.sel.as_ref().filter(|s| s.page == k) {
                items.extend(s.rects.iter().map(|x| Prim::Fill { rect: rect_on(rc, size, *x), radius: d * 2.0, corner: 1.0, color: r.select.0 }));
            }
            ui.prims(items);
        }
        ui.prims([Prim::Unclip]);
        // 分屏时在阅读区右缘画一道极细分隔线，避免和右边白板硬切。
        if !self.full {
            ui.prims([Prim::Fill { rect: [area[2] - d, 0.0, area[2], f.win[1]], radius: 0.0, corner: 1.0, color: theme.ui_style("read_floor", &[]).fill.0 }]);
        }

        // 顶栏（全部收在 area 以内，不溢出到右边白板）：左边返回 + 裁切后的路径，右边页码 + 白板选择 + 缩放 + 全屏。
        let b = page_shell::back(theme, d);
        let w = b[2] - b[0];
        let gap = r.tool_gap * d;
        let mid = (b[1] + b[3]) / 2.0;
        let right_edge = area[2] - b[0];
        let half_r = [right_edge - w, b[1], right_edge, b[3]];
        let zoom_r = [half_r[0] - gap - w, b[1], half_r[0] - gap, b[3]];
        let board_label = self.target.label();
        let board_w = (crate::paint::width(&mut self.measure, theme, board_label, &theme.ui_style("read_pages", &[]).title) * d + w).clamp(w * r.board_btn[0], w * r.board_btn[1]);
        let board_r = [zoom_r[0] - gap - board_w, b[1], zoom_r[0] - gap, b[3]];
        self.board_btn = board_r;
        let [pw, ph] = theme.ui_style("read_pages", &[]).size.map(|v| v * d);
        let pages_r = [board_r[0] - gap - pw, mid - ph / 2.0, board_r[0] - gap, mid + ph / 2.0];

        ui.icon_button_as(id("back"), b, Icon::ChevronLeft, "round_button", Flags::default());
        let path_x = b[2] + theme.ui.page.bar_gap * d;
        let path_max = (pages_r[0] - gap).max(path_x);
        ui.prims([Prim::Clip { rect: [path_x, b[1] - gap, path_max, b[3] + gap], radius: 0.0, corner: 1.0 }]);
        ui.path([path_x, mid], &[&r.title, theme.shown_title(&self.book.title).0], false, &mut self.measure);
        ui.prims([Prim::Unclip]);

        let current = visible.iter().find(|&&k| shown[k as usize][3] > f.win[1] / 3.0).map_or(0, |k| k + 1);
        ui.label(pages_r, &r.pages.replacen("{}", &current.to_string(), 1).replacen("{}", &sizes.len().to_string(), 1), "read_pages");
        ui.button_as(id("board_pick"), board_r, None, board_label, "round_button", Flags::default());
        ui.icon_button_as(id("zoom"), zoom_r, Icon::Search, "round_button", Flags::default());
        ui.icon_button_as(id("half"), half_r, Icon::Half, "round_button", Flags { selected: self.full, ..Flags::default() });
        self.board_menu.frame(ui, theme, d, area);

        // 正下方悬浮阅读工具栏（同编辑页 page_pen 风格）：选字 · 框选 · 荧光笔 · 画笔 · 橡皮擦。
        let btn = ui.size("toolbar_tool");
        let pad = theme.ui_style("page_pen", &[]).padding * d;
        let dock_w = pad + DOCK_TOOLS as f32 * (btn[0] + pad);
        let dock_h = btn[1] + pad * 2.0;
        let dock_x = (area[0] + area[2] - dock_w) / 2.0;
        let dock_y = area[3] - dock_h - theme.ui.page.bar_gap * d;
        let dock = [dock_x, dock_y, dock_x + dock_w, dock_y + dock_h];
        self.dock_rect = Some(dock);
        ui.surface(id("dock"), dock, "page_pen");
        let cell = |k: usize| {
            let x = dock[0] + pad + k as f32 * (btn[0] + pad);
            [x, dock[1] + pad, x + btn[0], dock[1] + pad + btn[1]]
        };
        let is_on = |t: ReadTool| Flags { selected: self.tool == t, disabled: false };
        ui.tool_button(id("tool_select"), cell(0), Icon::Text, "toolbar_tool", "toolbar_tint", is_on(ReadTool::Select));
        ui.icon_button_as(id("tool_crop"), cell(1), Icon::Frame, "toolbar_tool", is_on(ReadTool::Crop));
        // 荧光笔图标：斜置暖黄半透明荧光笔带，一眼识别。
        let hc = cell(2);
        let (hx, hy) = ((hc[0] + hc[2]) / 2.0, (hc[1] + hc[3]) / 2.0);
        let [hdx, hdy, hw] = r.hl_icon;
        let hl_icon = vec![
            Prim::Line { points: vec![[hx - hdx * d, hy + hdy * d], [hx + hdx * d, hy - hdy * d]], color: [hl_color[0], hl_color[1], hl_color[2], r.hl_alpha[1]], width: hw * d },
        ];
        ui.stroke_button(id("tool_hl"), hc, "toolbar_tool", hl_icon, is_on(ReadTool::Highlighter));
        // 画笔图标：朱红手绘波浪笔触。
        let pc = cell(3);
        let (px0, py0) = ((pc[0] + pc[2]) / 2.0, (pc[1] + pc[3]) / 2.0);
        let [pdx0, pdx1, pdy, pw] = r.pen_icon;
        let pen_icon = vec![
            Prim::Line {
                points: vec![[px0 - pdx0 * d, py0 + pdy * d], [px0 - pdx1 * d, py0 - pdy * d], [px0 + pdx1 * d, py0 + pdy * d], [px0 + pdx0 * d, py0 - pdy * d]],
                color: pen_color,
                width: pw * d,
            },
        ];
        ui.stroke_button(id("tool_pen"), pc, "toolbar_tool", pen_icon, is_on(ReadTool::Pen));
        ui.icon_button_as(id("tool_eraser"), cell(4), Icon::Eraser, "toolbar_tool", is_on(ReadTool::Eraser));

        if let Some(t) = take {
            ui.button_as(id("take"), t, None, &r.take, "square_button", Flags::default());
        }
        if let Some(n) = note {
            ui.button_as(id("note"), n, None, "注", "square_button", Flags::default());
        }
        ui.claim(if self.full { window } else { area });
        let busy = self.area.sweep() | self.flashing.sweep();
        if flash.is_some_and(|(_, p)| p >= 1.0) {
            self.flash = None;
        }
        Drawn { busy, visible, requests }
    }

    /// 顶栏、正下方悬浮工具栏、"摘"/"注"钮、右侧白板菜单点了什么。
    pub fn handle(&mut self, events: &[Event], snap: &kb_domain::Snapshot) -> Handled {
        let mut out = Handled { back: false, excerpt: None, board: None };
        if let Some((picked, ())) = self.board_menu.handle(events) {
            self.target = picked.clone();
            out.board = Some(picked);
            return out;
        }
        for e in events {
            let Event::Clicked(i) = *e else { continue };
            if i == id("back") {
                out.back = true;
            } else if i == id("tool_select") {
                self.tool = ReadTool::Select;
            } else if i == id("tool_crop") {
                self.tool = ReadTool::Crop;
            } else if i == id("tool_hl") {
                self.tool = ReadTool::Highlighter;
            } else if i == id("tool_pen") {
                self.tool = ReadTool::Pen;
            } else if i == id("tool_eraser") {
                self.tool = ReadTool::Eraser;
            } else if i == id("zoom") {
                self.zoom += 1;
            } else if i == id("half") {
                self.full = !self.full;
            } else if i == id("board_pick") {
                let mut rows = vec![
                    Row { act: BoardTarget::Book, icon: Some(Icon::Book), label: "本书专属白板".into(), selected: self.target == BoardTarget::Book },
                    Row { act: BoardTarget::Main, icon: Some(Icon::Board), label: "主白板".into(), selected: self.target == BoardTarget::Main },
                ];
                for (bid, name) in kb_domain::board::all(snap) {
                    if name == "main" || name == self.book.title {
                        continue;
                    }
                    let act = BoardTarget::Board { id: bid, name: name.clone() };
                    let selected = self.target == act;
                    rows.push(Row { act, icon: Some(Icon::Frame), label: name, selected });
                }
                self.board_menu.open(self.board_btn, menu_column(rows), None, ());
            } else if i == id("take") {
                out.excerpt = self.excerpt(snap).map(|r| (r, false));
            } else if i == id("note") {
                out.excerpt = self.excerpt(snap).map(|r| (r, true));
            }
        }
        out
    }
}

/// 点 p 到线段 ab 的最短距离（PDF 点）。
fn point_to_seg(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 1e-6 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - (a[0] + dx * t)).hypot(p[1] - (a[1] + dy * t))
}

/// 橡皮擦：收集该页上任意线段距离点击/拖动位置 `radius`（PDF 点）以内的持久化手绘或荧光笔笔迹 id。
fn hit_pdf_strokes(snap: &Snapshot, book: Id, page: u32, at: [f32; 2], radius: f32, hit: &mut HashSet<Id>) {
    for st in snap.strokes.values() {
        if !st.page.as_ref().is_some_and(|p| p.note == book && p.at == At::Pdf { page }) {
            continue;
        }
        let touched = if st.points.len() >= 2 {
            st.points.windows(2).any(|w| point_to_seg(at, [w[0][0] as f32, w[0][1] as f32], [w[1][0] as f32, w[1][1] as f32]) <= radius)
        } else {
            st.points.iter().any(|p| (p[0] as f32 - at[0]).hypot(p[1] as f32 - at[1]) <= radius)
        };
        if touched {
            hit.insert(st.id);
        }
    }
}

/// 摘过的字下面一笔朱红细线：贴着每行底下 line[1]，中间最粗 line[0]、首尾收细；p < 1 时只写到全长的 p（回跳那一下）。
fn underline(items: &mut Vec<Prim>, r: &ReadRule, rows: &[Rect], p: f32, d: f32) {
    let total: f32 = rows.iter().map(|s| s[2] - s[0]).sum();
    let mut left = total * p;
    // 一行分几段描出两条边：粗细按 sin 收到两头为 0。
    const STEPS: usize = 12;
    for s in rows {
        if left <= 0.0 {
            break;
        }
        let (x0, len) = (s[0], (s[2] - s[0]).min(left));
        left -= len;
        let y = s[3] + r.line[1] * d;
        let t = r.line[0] * d;
        let edge = |sign: f32| (0..=STEPS).map(move |i| {
            let u = i as f32 / STEPS as f32;
            [x0 + len * u, y + sign * t / 2.0 * (u * std::f32::consts::PI).sin()]
        });
        let ring: Vec<[f32; 2]> = edge(-1.0).chain(edge(1.0).collect::<Vec<_>>().into_iter().rev()).collect();
        items.push(Prim::Poly { rings: vec![ring], color: r.mark.0 });
    }
}

/// 框过的区域四角朱红裁切线：每角两笔，长 crop[0]、粗 crop[1]。
fn crops(items: &mut Vec<Prim>, r: &ReadRule, s: Rect, d: f32) {
    let (len, w) = (r.crop[0] * d, r.crop[1] * d);
    for (x, y, dx, dy) in [(s[0], s[1], 1.0, 1.0), (s[2], s[1], -1.0, 1.0), (s[0], s[3], 1.0, -1.0), (s[2], s[3], -1.0, -1.0)] {
        items.push(Prim::Line { points: vec![[x + dx * len, y], [x, y], [x, y + dy * len]], color: r.mark.0, width: w });
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::Stroke;

    use super::*;

    /// P0-11：PDF 橡皮擦按点到线段距离命中（快速直线荧光笔中段也能擦中），且严格隔离页码与书本。
    #[test]
    fn pdf_eraser_hits_stroke_segments_and_isolates_pages() {
        let book = Id(10);
        let mut st = Stroke::new(Id(1), Id(0), "highlighter", vec![[0.0, 100.0, 1.0], [200.0, 100.0, 1.0]]);
        st.page = Some(PageAnchor { note: book, at: At::Pdf { page: 1 }, home: [0.0, 0.0] });
        let snap = Snapshot { strokes: [(st.id, st)].into(), ..Snapshot::default() };

        let mut hit = HashSet::new();
        // 线段中点（距两端点各 100pt）必须被半径 10pt 的橡皮擦命中。
        hit_pdf_strokes(&snap, book, 1, [100.0, 104.0], 10.0, &mut hit);
        assert!(hit.contains(&Id(1)));

        // 其他页码或远离线段不命中。
        let mut other_page = HashSet::new();
        hit_pdf_strokes(&snap, book, 0, [100.0, 100.0], 10.0, &mut other_page);
        assert!(other_page.is_empty());

        let mut far = HashSet::new();
        hit_pdf_strokes(&snap, book, 1, [100.0, 130.0], 10.0, &mut far);
        assert!(far.is_empty());
    }
}
