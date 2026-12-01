//! 阅读页（design/reading.md 第 2、4 节，ui-redesign.md「阅读规矩」）：
//! - 左边书页右缘支持自由拖拽调整宽度（指针移到边缘变为双箭头，无多余提示，去掉右上角全屏钮）；
//! - 顶栏右侧：页码 · 本书白板（点击唤起独立可缩放书籍白板弹窗 / 跳转主白板）· 目录（PDF 书签树 / 摘录索引）· 书内搜索（放大镜）；
//! - 选字摘录默认直接支持（像浏览器一样在有文字的 PDF 上拖即选字，不占单独按钮）；
//! - 正下方 5 颗悬浮工具：框选截图 · T 文字标注 · 荧光笔（再点/双击出颜色与粗细二级面板）· 画笔（再点/双击出颜色与粗细二级面板）· 橡皮擦；
//! - 选区正上方浮出 MarginNote 风格动作条：[●黄 ●绿 ●蓝 ●粉 ●紫] [摘] [注]；
//!   文字摘录在原文留对应颜色半透明高亮条，框选摘录真正裁出高清 PNG 截图并在原文留彩色半透明实线框；点原文标注可定位对应卡片。

use std::collections::{HashMap, HashSet};

use kb_domain::{
    Id, Snapshot,
    page_anchor::{At, PageAnchor},
};
use kb_motion::Motion;
use kb_reader::{OutlineItem, SearchHit, TextLayer, Tile};
use kb_scene::{
    draw::{Align, Prim, Rect},
    measure,
};
use kb_theme::{ReadRule, Rgba, Theme};
use kb_ui::{Cursor, Event, Flags, Icon, Key, Ui, geom::contains, id::Id as UiId};
use serde_json::{Value, json};

use super::{Book, data::Mark};
use crate::{
    egui_layer::{bare, line_field},
    layers::PAGE,
    measure::Measure,
    ops::Request,
    overlays::PageIn,
    page_shell,
};

/// 摘录的 `quote` 在选中文字前后各多带几个字（书换版本时按原文找回位置，reading.md 第 3 节）。
const CONTEXT: usize = 20;

/// MarginNote 风格摘录 / 荧光笔 / 画笔可选的 5 种主题色板名。
const PALETTE: [&str; 5] = ["sun", "green", "sky", "coral", "violet"];

/// 荧光笔 / 画笔的 3 档粗细（倍数与名称）。
const WIDTHS: [(&str, f32); 3] = [("细", 0.65), ("中", 1.0), ("粗", 1.6)];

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
            BoardTarget::Main => crate::board_picker::MAIN,
            BoardTarget::Board { name, .. } => name.as_str(),
        }
    }
}

fn id(part: &str) -> UiId {
    UiId::new("read_book").part(part)
}

/// 书占的那块（屏幕像素）：按可调分屏比例 `split`（0.26..=1.0）。
pub fn column(r: &ReadRule, win: [f32; 2], full: bool) -> Rect {
    [0.0, 0.0, if full { win[0] } else { win[0] * r.split }, win[1]]
}

fn column_split(win: [f32; 2], split: f32) -> Rect {
    [0.0, 0.0, win[0] * split.clamp(0.26, 1.0), win[1]]
}

/// 每页没滚动时的屏幕矩形。sizes：每页尺寸（点）。
pub fn pages(r: &ReadRule, area: Rect, sizes: &[[f32; 2]], zoom: f32, full: bool, d: f32) -> Vec<Rect> {
    let base = if full { r.fill_w } else { r.page_w };
    let width = (base * d).min((area[2] - area[0] - 2.0 * r.side * d).max(160.0 * d)) * zoom;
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

/// 页面坐标 → 屏幕：rc 是这页纸的屏幕矩形，size 是页尺寸（点）。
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

/// 正下方 5 颗悬浮阅读工具；默认态 `Select` 不高亮任何按钮（在有文字的 PDF 上拖即选字）。
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReadTool {
    Select,
    Crop,
    TextNote,
    Highlighter,
    Pen,
    Eraser,
}

const DOCK_TOOLS: usize = 5;

/// 页上手绘 / 荧光笔 / 文字批注（存 PDF 页面坐标，随滚动和缩放保持对齐；持久化走 `draw` / `erase` 命令与 `PageAnchor::Pdf`）。
#[derive(Clone)]
struct InkStroke {
    page: u32,
    highlighter: bool,
    color: String,
    size: f32,
    label: Option<String>,
    points: Vec<[f32; 2]>,
}

/// 正在书页上输入的 T 文字标注框（PDF 页面坐标 + 草稿文字）。
struct TextDraft {
    page: u32,
    at: [f32; 2],
    text: String,
    fresh: bool,
    rect: Rect,
}

struct Drag {
    page: u32,
    from: [f32; 2],
    start: [f32; 2],
    tool: ReadTool,
}

struct Sel {
    page: u32,
    rects: Vec<[f32; 4]>,
    text: String,
    quote: String,
    cropped: bool,
}

/// 框选摘录需要文档线程裁剪高清 PNG 截图后再发给命令线程建卡。
pub struct CropJob {
    pub page: u32,
    pub rect: [f32; 4],
    pub args: Value,
    pub open_note: bool,
}

/// 书内搜索状态。
#[derive(Default)]
struct BookSearch {
    open: bool,
    query: String,
    submitted: String,
    fresh: bool,
    hits: Vec<SearchHit>,
    index: usize,
    input_rect: Option<Rect>,
    panel_rect: Option<Rect>,
}

/// 读到哪（design/reading.md 第 3 节）：进书先等命令线程回上次那页（回来之前不记，免得拿第 1 页盖掉它），
/// 页码出来后滚过去并记一次当前页（刷新 `reading.at`，只读第 1 页不翻页也算读过）；之后页码一变就记一次。
enum Place {
    Asking,
    Resume(u32),
    /// 记过的页码；0 = 还没记过。
    At(u32),
}

pub struct Reading {
    pub book: Book,
    place: Place,
    pub full: bool,
    /// 可拖拽调整的分屏比例（0.26..=1.0）；未拖过时取主题默认 `r.split`。
    split: Option<f32>,
    dragging_edge: bool,
    on_edge: bool,
    /// 当前阅读工具（默认 Select = 浏览器式选字，5 颗底栏钮切换 框选 / T文字标注 / 荧光笔 / 画笔 / 橡皮擦）。
    tool: ReadTool,
    /// 荧光笔与画笔的当前颜色（主题色板名）与粗细倍数；点开二级面板可调。
    hl_color: String,
    hl_size: f32,
    pen_color: String,
    pen_size: f32,
    /// 二级样式面板开着哪一种（Highlighter 或 Pen）。
    style_pop: Option<ReadTool>,
    style_pop_rect: Option<Rect>,
    /// 摘录颜色（MarginNote 风格 5 色点，默认暖黄 sun）。
    excerpt_color: String,
    /// 正在书页上输入的 T 文字标注。
    text_draft: Option<TextDraft>,
    /// 书内搜索状态与目录抽屉状态。
    search: BookSearch,
    toc_open: bool,
    toc_rect: Option<Rect>,
    live_stroke: Option<InkStroke>,
    pending_draw: Vec<(u64, InkStroke)>,
    erasing: HashSet<Id>,
    pending_erase: Vec<(u64, HashSet<Id>)>,
    dock_rect: Option<Rect>,
    /// 右侧白板选择：本书专属白板 / 主白板 / 任意子白板。
    pub target: BoardTarget,
    zoom: f32,
    scroll: f32,
    area: Motion<[f32; 4]>,
    drag: Option<Drag>,
    sel: Option<Sel>,
    /// 选区正上方浮条矩形（按在上面不算重新选字）。
    bar_rect: Option<Rect>,
    /// 书页上已有摘录标注的屏幕命中区（点击可定位对应白板卡片）。
    mark_hits: Vec<(Rect, Id)>,
    clicked_mark: Option<Id>,
    /// 回跳：等页尺寸到了再滚过去；那一笔重写一遍。
    goto: Option<(u32, Vec<[f32; 4]>)>,
    flash: Option<Id>,
    flashing: Motion<f32>,
    measure: Measure,
    /// 本帧需要发往文档线程的书内搜索查询。
    want_search: Option<String>,
}

/// 这一帧画完的结果：还要不要接着画、看得见的页（要文字层）、本帧产生的持久化请求。
pub struct Drawn {
    pub busy: bool,
    pub visible: Vec<u32>,
    pub requests: Vec<Request>,
    pub crop: Option<CropJob>,
    pub search_query: Option<String>,
}

/// 顶栏 / 工具栏 / 原文点击结果。
pub struct Handled {
    pub back: bool,
    pub excerpt: Option<(Request, bool)>,
    pub crop: Option<CropJob>,
    /// 点击顶栏「本书白板」：呼出可缩放独立白板弹窗（或聚焦右侧白板）。
    pub open_board: bool,
    /// 点击原文彩色标注框：在白板上定位并高亮对应摘录卡。
    pub focus_card: Option<Id>,
}

fn palette_rgba(theme: &Theme, name: &str, fallback: Rgba) -> Rgba {
    theme.family(name).and_then(|f| f.get("solid")).unwrap_or(fallback)
}

impl Reading {
    pub fn new(book: Book) -> Self {
        Self {
            book,
            place: Place::Asking,
            full: false,
            split: None,
            dragging_edge: false,
            on_edge: false,
            tool: ReadTool::Select,
            hl_color: "sun".into(),
            hl_size: 1.0,
            pen_color: "coral".into(),
            pen_size: 1.0,
            style_pop: None,
            style_pop_rect: None,
            excerpt_color: "sun".into(),
            text_draft: None,
            search: BookSearch::default(),
            toc_open: false,
            toc_rect: None,
            live_stroke: None,
            pending_draw: Vec::new(),
            erasing: HashSet::new(),
            pending_erase: Vec::new(),
            dock_rect: None,
            target: BoardTarget::Book,
            zoom: 1.0,
            scroll: 0.0,
            area: Motion::default(),
            drag: None,
            sel: None,
            bar_rect: None,
            mark_hits: Vec::new(),
            clicked_mark: None,
            goto: None,
            flash: None,
            flashing: Motion::default(),
            measure: Measure::default(),
            want_search: None,
        }
    }

    /// 当前实际分屏比例（0.26..=1.0）。
    pub fn split_ratio(&self, default: f32) -> f32 {
        if self.full { 1.0 } else { self.split.unwrap_or(default).clamp(0.26, 1.0) }
    }

    /// 收到文档线程的书内搜索结果。
    pub fn set_search_hits(&mut self, query: String, hits: Vec<SearchHit>) {
        if self.search.query.trim() != query.trim() {
            return;
        }
        self.search.hits = hits;
        self.search.index = 0;
        if let Some(first) = self.search.hits.first() {
            self.goto = Some((first.page, first.rects.clone()));
        }
    }

    /// 阅读页里的分层 Esc：先关文字标注框 / 二级样式面板 / 搜索栏 / 目录抽屉 → 再清选区 → 再退回默认选字 → 返回 false 退回书架。
    pub fn escape(&mut self) -> bool {
        if self.text_draft.take().is_some() {
            return true;
        }
        if self.style_pop.take().is_some() {
            return true;
        }
        if self.search.open {
            self.search.open = false;
            self.search.hits.clear();
            return true;
        }
        if self.toc_open {
            self.toc_open = false;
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

    /// 上次读到第几页回来了（没读过是 None）。只认第一次。
    pub fn resume(&mut self, page: Option<u32>) {
        if matches!(self.place, Place::Asking) {
            self.place = page.map_or(Place::At(0), Place::Resume);
        }
    }

    /// 回跳到这张摘录：滚到那一页、那几个矩形，标记重写一遍。
    pub fn goto(&mut self, node: Id, page: u32, rects: Vec<[f32; 4]>) {
        self.goto = Some((page, rects));
        self.flash = Some(node);
        self.flashing = Motion::default();
    }

    /// 构造 excerpt 命令参数（含目标白板与 MarginNote 标注色）。
    fn build_excerpt_args(&self, snap: &Snapshot, s: &Sel) -> Value {
        let mut args = json!({
            "book": self.book.id.to_string(),
            "page": s.page + 1,
            "rects": s.rects,
            "quote": s.quote,
            "color": self.excerpt_color,
        });
        if !s.cropped {
            args["text"] = json!(s.text);
        }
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
        args
    }

    /// 执行摘录：文字摘录直接发 `Request::Act("excerpt", ...)`，框选截图返回 `CropJob` 让文档线程裁高清 PNG。
    fn trigger_excerpt(&mut self, snap: &Snapshot, open_note: bool) -> (Option<(Request, bool)>, Option<CropJob>) {
        let Some(s) = self.sel.take() else { return (None, None) };
        let args = self.build_excerpt_args(snap, &s);
        if s.cropped
            && let Some(&rect) = s.rects.first()
        {
            return (None, Some(CropJob { page: s.page, rect, args, open_note }));
        }
        (Some((Request::Act("excerpt", args), open_note)), None)
    }

    /// p 落在书页上面叠着的东西里（动作条、底栏、二级面板、目录、搜索栏、文字标注框）：不算点书页。
    fn on_overlay(&self, p: [f32; 2]) -> bool {
        self.bar_rect.is_some_and(|b| contains(b, p))
            || self.dock_rect.is_some_and(|dk| contains(dk, p))
            || self.style_pop_rect.is_some_and(|sp| contains(sp, p))
            || (self.toc_open && self.toc_rect.is_some_and(|rc| contains(rc, p)))
            || (self.search.open && self.search.panel_rect.is_some_and(|rc| contains(rc, p)))
            || self.text_draft.as_ref().is_some_and(|td| contains(td.rect, p))
    }

    /// 画这一帧（PAGE 层）。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        ui: &mut Ui,
        f: &PageIn,
        sizes: &[[f32; 2]],
        layers: &HashMap<u32, TextLayer>,
        marks: &[Mark],
        outline: &[OutlineItem],
    ) -> Drawn {
        let (r, d, theme) = (&f.theme.ui.read, f.dpr, f.theme);
        self.area.reduced = f.reduced;
        self.flashing.reduced = f.reduced;

        // 1) 右边缘自由拖拽调整阅读区宽度（仅指针移到边缘变为左右双箭头，不画多余提示）
        let cur_split = self.split_ratio(r.split);
        let cur_edge_x = f.win[0] * cur_split;
        let edge_slop = 7.0 * d;
        self.on_edge = f.input.pointer.is_some_and(|p| (p[0] - cur_edge_x).abs() <= edge_slop && p[1] >= 0.0 && p[1] <= f.win[1]);
        if !f.input.down {
            self.dragging_edge = false;
        } else if self.dragging_edge
            && let Some(p) = f.input.pointer
        {
            let next = (p[0] / f.win[0].max(1.0)).clamp(0.26, 1.0);
            self.split = Some(next);
            self.full = next >= 0.985;
        } else if f.input.pressed && self.on_edge {
            self.dragging_edge = true;
            self.full = false;
        }

        let target_area = column_split(f.win, self.split_ratio(r.split));
        let mut tr = theme.transition("read_half");
        if self.dragging_edge {
            tr.ms = 0.0;
        }
        let area = self.area.drive(0, target_area, tr, f.now);
        let is_wide = (area[2] - area[0]) >= f.win[0] * 0.72;
        let laid = pages(r, area, sizes, self.zoom, is_wide, d);
        let height = laid.last().map_or(0.0, |l| l[3] + r.top * d);
        let most = (height - f.win[1]).max(0.0);

        // 回到上次那页的页顶；同一帧还有回跳时下面的回跳盖过它。
        if let Place::Resume(page) = self.place
            && let Some(last) = laid.len().checked_sub(1)
        {
            self.scroll = laid[(page.saturating_sub(1) as usize).min(last)][1] - r.top * d;
            self.place = Place::At(0);
        }
        if let Some((page, rects)) = self.goto.take_if(|(p, _)| (*p as usize) < laid.len()) {
            let k = page as usize;
            let top = rects.iter().map(|x| rect_on(laid[k], sizes[k], *x)[1]).fold(f32::INFINITY, f32::min);
            let top = if top.is_finite() { top } else { laid[k][1] };
            self.scroll = top - f.win[1] / 3.0;
        }
        let over = f.input.pointer.filter(|&p| contains(area, p) && ui.top(p) == PAGE && !self.dragging_edge && !self.on_edge);
        let in_toc = self.toc_open && f.input.pointer.is_some_and(|p| self.toc_rect.is_some_and(|rc| contains(rc, p)));
        if over.is_some() && !in_toc {
            self.scroll += f.input.wheel;
        }
        self.scroll = self.scroll.clamp(0.0, most);
        let shown: Vec<Rect> = laid.iter().map(|l| [l[0], l[1] - self.scroll, l[2], l[3] - self.scroll]).collect();
        let visible: Vec<u32> = (0..shown.len() as u32).filter(|&k| shown[k as usize][3] > 0.0 && shown[k as usize][1] < f.win[1]).collect();

        self.pending_draw.retain(|(rev, _)| *rev == f.snap.rev);
        self.pending_erase.retain(|(rev, _)| *rev == f.snap.rev);
        let mut requests = Vec::new();
        let mut crop_job = None;

        // 书页交互：按工具栏、二级面板、动作条、目录抽屉、搜索栏、顶栏都不触发书页拖动。
        let page_at = |p: [f32; 2]| visible.iter().copied().find(|&k| contains(shown[k as usize], p));
        let top_bar_h = (r.top * r.top_bar_ratio) * d;

        if f.input.pressed
            && let Some(p) = over
            && p[1] > top_bar_h
            && !self.on_overlay(p)
        {
            // 点到二级面板外自动收起样式面板
            self.style_pop = None;
            // 若正在输入文字标注，点到别处先提交已有文字
            if let Some(td) = self.text_draft.take() {
                self.commit_text_draft(td, f.snap.rev, &mut requests);
            }
            self.sel = None;
            self.live_stroke = None;
            self.erasing.clear();
            if let Some(k) = page_at(p) {
                let from = to_page(shown[k as usize], sizes[k as usize], p);
                match self.tool {
                    ReadTool::Highlighter => {
                        self.live_stroke = Some(InkStroke { page: k, highlighter: true, color: self.hl_color.clone(), size: self.hl_size, label: None, points: vec![from] });
                        self.drag = Some(Drag { page: k, from, start: p, tool: ReadTool::Highlighter });
                    }
                    ReadTool::Pen => {
                        self.live_stroke = Some(InkStroke { page: k, highlighter: false, color: self.pen_color.clone(), size: self.pen_size, label: None, points: vec![from] });
                        self.drag = Some(Drag { page: k, from, start: p, tool: ReadTool::Pen });
                    }
                    ReadTool::Eraser => {
                        hit_pdf_strokes(f.snap, self.book.id, k, from, r.eraser_pt, &mut self.erasing);
                        self.drag = Some(Drag { page: k, from, start: p, tool: ReadTool::Eraser });
                    }
                    ReadTool::Crop => {
                        self.drag = Some(Drag { page: k, from, start: p, tool: ReadTool::Crop });
                    }
                    ReadTool::TextNote => {
                        // T 文字标注：点击书页任意位置立即打开文字批注输入框！
                        let bw = 200.0 * d;
                        let bh = 32.0 * d;
                        let bx = p[0].clamp(area[0] + 8.0 * d, (area[2] - bw - 8.0 * d).max(area[0] + 8.0 * d));
                        let by = (p[1] - bh / 2.0).clamp(top_bar_h + 4.0 * d, (f.win[1] - bh - 4.0 * d).max(top_bar_h + 4.0 * d));
                        self.text_draft = Some(TextDraft { page: k, at: from, text: String::new(), fresh: true, rect: [bx, by, bx + bw, by + bh] });
                    }
                    ReadTool::Select => {
                        // 默认态：如果点在已有原文彩色摘录框上（且不拖动），松手时定位白板对应卡片；拖动则直接选字！
                        self.drag = Some(Drag { page: k, from, start: p, tool: ReadTool::Select });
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
                                let label = format!("第 {} 页框选截图", g.page + 1);
                                self.sel = Some(Sel { page: g.page, rects: vec![[x0, y0, x1 - x0, y1 - y0]], text: String::new(), quote: label, cropped: true });
                            }
                        }
                    }
                    ReadTool::Select => {
                        let far = (p[0] - g.start[0]).hypot(p[1] - g.start[1]) > r.drag * d;
                        if far && let Some(layer) = layers.get(&g.page) {
                            self.sel = kb_reader::span(layer, g.from, to).map(|range| {
                                let wide = range.start.saturating_sub(CONTEXT)..(range.end + CONTEXT).min(layer.chars.len());
                                Sel {
                                    page: g.page,
                                    rects: kb_reader::rects(layer, range.clone()),
                                    text: kb_reader::quote(layer, range).trim().to_string(),
                                    quote: kb_reader::quote(layer, wide),
                                    cropped: false,
                                }
                            });
                        }
                    }
                    ReadTool::TextNote => {}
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
                requests.push(Request::Draw(json!({
                    "brush": brush,
                    "color": st.color,
                    "size": st.size,
                    "points": pts,
                    "page": anchor,
                })));
                self.pending_draw.push((f.snap.rev, st));
            }
            if !self.erasing.is_empty() {
                let ids: HashSet<Id> = std::mem::take(&mut self.erasing);
                let mut list: Vec<Id> = ids.iter().copied().collect();
                list.sort();
                requests.push(Request::Erase(list));
                self.pending_erase.push((f.snap.rev, ids));
            }
            // 默认态下单击已有原文彩色摘录框 → 定位并高亮右侧白板上的对应卡片！
            if let Some(g) = self.drag.take()
                && g.tool == ReadTool::Select
                && self.sel.is_none()
                && let Some(p) = f.input.pointer
                && (p[0] - g.start[0]).hypot(p[1] - g.start[1]) <= r.drag * d
                && let Some(&(_, node)) = self.mark_hits.iter().find(|(rc, _)| contains(*rc, p))
            {
                self.clicked_mark = Some(node);
            }
        }

        if self.text_draft.is_none()
            && !self.search.open
            && f.input.key(Key::Enter)
            && self.sel.is_some()
        {
            let (req, crop) = self.trigger_excerpt(f.snap, false);
            if let Some((rq, _)) = req {
                requests.push(rq);
            }
            crop_job = crop;
        }

        // 回跳的那一笔写到哪了（0 → 1）。
        let flash = self.flash.map(|n| (n, self.flashing.drive_from(0, 0.0, 1.0, theme.transition("excerpt_flash"), f.now)));

        // 2) 渲染书页 + MarginNote 彩色原文标注 + 笔迹 + 文字标注 + 搜索高亮 + 选区预览
        let desk = theme.global.background.0;
        let paper_st = theme.ui_style("page_paper", &[]);
        let hl_cur_rgba = palette_rgba(theme, &self.hl_color, r.mark);
        let pen_cur_rgba = palette_rgba(theme, &self.pen_color, r.mark);
        let sel_rgba = palette_rgba(theme, &self.excerpt_color, r.mark);
        let hidden_erase = |id: &Id| self.erasing.contains(id) || self.pending_erase.iter().any(|(_, set)| set.contains(id));

        self.mark_hits.clear();
        ui.prims([Prim::Fill { rect: area, radius: 0.0, corner: 1.0, color: desk }, Prim::Clip { rect: area, radius: 0.0, corner: 1.0 }]);
        let src_id = self.book.id.to_string();
        for &k in &visible {
            let (rc, size) = (shown[k as usize], sizes[k as usize]);
            ui.surface(id("paper").child(k as usize), rc, "page_paper");
            ui.prims([
                Prim::Clip { rect: rc, radius: paper_st.radius * d, corner: paper_st.corner },
                Prim::Image { rect: rc, src: crate::books::page_src(&src_id, k, Tile::WHOLE), alpha: 1.0 },
                Prim::Unclip,
            ]);
            let mut items = Vec::new();
            // MarginNote 风格彩色原文框 / 高亮条
            for m in marks.iter().filter(|m| m.page == k) {
                let screen: Vec<Rect> = m.rects.iter().map(|x| rect_on(rc, size, *x)).collect();
                for &sr in &screen {
                    self.mark_hits.push((sr, m.node));
                }
                let p = flash.filter(|(n, _)| *n == m.node).map_or(1.0, |(_, p)| p);
                let col = m.color.as_deref().map_or_else(|| palette_rgba(theme, "sun", r.mark), |c| palette_rgba(theme, c, r.mark));
                if m.framed {
                    screen.iter().for_each(|s| color_box(&mut items, theme, col, *s, p, d));
                } else {
                    color_highlight(&mut items, theme, col, &screen, p, d);
                }
            }
            // 书内搜索命中高亮
            if self.search.open {
                let hit_c = palette_rgba(theme, "coral", r.mark);
                for (hi, h) in self.search.hits.iter().enumerate().filter(|(_, h)| h.page == k) {
                    let alpha = if hi == self.search.index { 0.42 } else { 0.2 };
                    for x in &h.rects {
                        items.push(Prim::Fill { rect: rect_on(rc, size, *x), radius: theme.ui_style("read_mark", &[]).radius * d, corner: 1.0, color: hit_c.alpha(alpha) });
                    }
                }
            }
            // 持久化手绘、荧光笔、T 文字标注
            let scale = (rc[2] - rc[0]) / size[0];
            let draw_stroke = |items: &mut Vec<Prim>, is_hl: bool, color_name: Option<&str>, sz: f32, label: Option<&str>, pts: Vec<[f32; 2]>| {
                let fallback = if is_hl { hl_cur_rgba } else { pen_cur_rgba };
                let base = color_name.map_or(fallback, |c| palette_rgba(theme, c, fallback));
                if let Some(txt) = label.filter(|t| !t.is_empty())
                    && let Some(&origin) = pts.first()
                {
                    let ts = &theme.ui_style("page_paper", &[]).body;
                    let font_sz = (13.0 * scale).clamp(11.0 * d, 24.0 * d);
                    let w = (measure::width(txt, font_sz / d, ts.tracking) * d + 12.0 * d).max(40.0 * d);
                    let lh = font_sz * 1.4;
                    let box_r = [origin[0], origin[1] - lh / 2.0, origin[0] + w, origin[1] + lh / 2.0];
                    items.push(Prim::Fill { rect: box_r, radius: theme.ui_style("read_tip", &[]).radius * d, corner: 1.0, color: theme.ui_style("page_paper", &[]).fill.alpha(0.92) });
                    items.push(Prim::Line {
                        points: vec![[box_r[0], box_r[1]], [box_r[2], box_r[1]], [box_r[2], box_r[3]], [box_r[0], box_r[3]], [box_r[0], box_r[1]]],
                        color: base.alpha(0.65),
                        width: 1.2 * d,
                    });
                    let note_ts = kb_theme::TextStyle { size: font_sz / d, color: base, max_lines: 1.0, ..*ts };
                    crate::paint::text(
                        items,
                        theme,
                        [box_r[0] + 6.0 * d, box_r[1] + (lh - font_sz) / 2.0],
                        w,
                        txt,
                        &note_ts,
                        d,
                        Align::Start,
                    );
                    return;
                }
                if pts.len() < 2 {
                    return;
                }
                let (color, width) = if is_hl {
                    (base.alpha(r.hl_alpha[0]), (r.hl_width[0] * scale * sz).max(r.hl_width[1] * d))
                } else {
                    (base.0, (r.pen_width[0] * scale * sz).max(r.pen_width[1] * d))
                };
                items.push(Prim::Line { points: pts, color, width });
            };
            for st in f.snap.strokes.values().filter(|s| {
                !hidden_erase(&s.id) && s.page.as_ref().is_some_and(|p| p.note == self.book.id && p.at == At::Pdf { page: k })
            }) {
                let pts: Vec<[f32; 2]> = st.points.iter().map(|pt| to_screen(rc, size, [pt[0] as f32, pt[1] as f32])).collect();
                draw_stroke(&mut items, st.tool == "highlighter", st.color.as_deref(), st.size.unwrap_or(1.0), st.label.as_deref(), pts);
            }
            for st in self.pending_draw.iter().map(|(_, s)| s).chain(self.live_stroke.as_ref()).filter(|s| s.page == k) {
                let pts: Vec<[f32; 2]> = st.points.iter().map(|pt| to_screen(rc, size, *pt)).collect();
                draw_stroke(&mut items, st.highlighter, Some(st.color.as_str()), st.size, st.label.as_deref(), pts);
            }
            // 当前选区预览（带所选 MarginNote 颜色）
            if let Some(s) = self.sel.as_ref().filter(|s| s.page == k) {
                for x in &s.rects {
                    let sr = rect_on(rc, size, *x);
                    if s.cropped {
                        color_box(&mut items, theme, sel_rgba, sr, 1.0, d);
                    } else {
                        items.push(Prim::Fill { rect: sr, radius: theme.ui_style("read_mark", &[]).radius * d, corner: 1.0, color: sel_rgba.alpha(0.32) });
                    }
                }
            }
            ui.prims(items);
        }
        ui.prims([Prim::Unclip]);

        // 右缘极细分隔线（不画多余拖动提示，仅鼠标移上去变双箭头）
        if !self.full {
            ui.prims([Prim::Fill { rect: [area[2] - d, 0.0, area[2], f.win[1]], radius: 0.0, corner: 1.0, color: theme.ui_style("read_floor", &[]).fill.0 }]);
        }

        // 3) 顶栏：去掉全屏钮，剩余按钮整体右移：页码 · 本书白板 · 目录 · 搜索（放大镜）
        let b = page_shell::back(theme, d);
        let w = b[2] - b[0];
        let gap = r.tool_gap * d;
        let mid = (b[1] + b[3]) / 2.0;
        let right_edge = area[2] - b[0];
        let search_r = [right_edge - w, b[1], right_edge, b[3]];
        let toc_r = [search_r[0] - gap - w, b[1], search_r[0] - gap, b[3]];
        let board_label = self.target.label();
        let board_w = (crate::paint::width(&mut self.measure, theme, board_label, &theme.ui_style("read_pages", &[]).title) * d + w + ui.size("icon")[0] + theme.ui_style("round_button", &[]).padding * d / 2.0).clamp(w * r.board_btn[0], w * r.board_btn[1]);
        let board_r = [toc_r[0] - gap - board_w, b[1], toc_r[0] - gap, b[3]];
        let [pw, ph] = theme.ui_style("read_pages", &[]).size.map(|v| v * d);
        let pages_r = [board_r[0] - gap - pw, mid - ph / 2.0, board_r[0] - gap, mid + ph / 2.0];

        ui.icon_button_as(id("back"), b, Icon::ChevronLeft, "round_button", Flags::default());
        let path_x = b[2] + theme.ui.page.bar_gap * d;
        let path_max = (pages_r[0] - gap).max(path_x);
        ui.prims([Prim::Clip { rect: [path_x, b[1] - gap, path_max, b[3] + gap], radius: 0.0, corner: 1.0 }]);
        ui.path([path_x, mid], &[&r.title, theme.shown_title(&self.book.title).0], false, &mut self.measure);
        ui.prims([Prim::Unclip]);

        let current = visible.iter().find(|&&k| shown[k as usize][3] > f.win[1] / 3.0).map_or(0, |k| k + 1);
        if let Place::At(saved) = self.place
            && current > 0
            && current != saved
        {
            self.place = Place::At(current);
            requests.push(Request::Reading(Some((self.book.id, current))));
        }
        ui.label(pages_r, &r.pages.replacen("{}", &current.to_string(), 1).replacen("{}", &sizes.len().to_string(), 1), "read_pages");
        ui.button_as(id("board_open"), board_r, Some(Icon::Board), board_label, "round_button", Flags::default());
        ui.icon_button_as(id("toc"), toc_r, Icon::Rows, "round_button", Flags { selected: self.toc_open, disabled: false });
        ui.icon_button_as(id("search"), search_r, Icon::Search, "round_button", Flags { selected: self.search.open, disabled: false });

        // 4) 书内搜索浮条（点放大镜呼出）
        self.search.panel_rect = None;
        self.search.input_rect = None;
        if self.search.open {
            let sw = (280.0 * d).min((area[2] - area[0] - 24.0 * d).max(180.0 * d));
            let sh = 38.0 * d;
            let sx = (search_r[2] - sw).max(area[0] + 12.0 * d);
            let sy = b[3] + gap;
            let sr = [sx, sy, sx + sw, sy + sh];
            self.search.panel_rect = Some(sr);
            ui.surface(id("search_bar"), sr, "page_pen");
            let btn_sz = 26.0 * d;
            let by = sy + (sh - btn_sz) / 2.0;
            let close_r = [sr[2] - 6.0 * d - btn_sz, by, sr[2] - 6.0 * d, by + btn_sz];
            let next_r = [close_r[0] - 2.0 * d - btn_sz, by, close_r[0] - 2.0 * d, by + btn_sz];
            let prev_r = [next_r[0] - 2.0 * d - btn_sz, by, next_r[0] - 2.0 * d, by + btn_sz];
            let count_w = 42.0 * d;
            let count_r = [prev_r[0] - 4.0 * d - count_w, sy, prev_r[0] - 4.0 * d, sy + sh];
            let inp_r = [sr[0] + 10.0 * d, sy + 4.0 * d, (count_r[0] - 4.0 * d).max(sr[0] + 40.0 * d), sy + sh - 4.0 * d];
            self.search.input_rect = Some(inp_r);
            if self.search.query.is_empty() {
                ui.label(inp_r, "书内搜索…", "input_hint");
            }
            let count_str = if self.search.hits.is_empty() {
                if self.search.query.trim().is_empty() { String::new() } else { "0".into() }
            } else {
                format!("{}/{}", self.search.index + 1, self.search.hits.len())
            };
            ui.label(count_r, &count_str, "read_pages");
            ui.icon_button_as(id("search_prev"), prev_r, Icon::ChevronUp, "toolbar_tool", Flags::default());
            ui.icon_button_as(id("search_next"), next_r, Icon::ChevronDown, "toolbar_tool", Flags::default());
            ui.icon_button_as(id("search_close"), close_r, Icon::Close, "toolbar_tool", Flags::default());
        }

        // 5) 阅读目录抽屉（PDF 内嵌目录树，若 PDF 无书签则展示摘录页索引）
        self.toc_rect = None;
        if self.toc_open {
            let tw = (260.0 * d).min((area[2] - area[0]) * 0.65);
            let tr = [area[0] + 12.0 * d, top_bar_h + 6.0 * d, area[0] + 12.0 * d + tw, f.win[1] - 72.0 * d];
            self.toc_rect = Some(tr);
            ui.surface(id("toc_panel"), tr, "chat_target_list");
            let pad = 10.0 * d;
            let row_h = ui.size("list_item")[1];
            ui.label([tr[0] + pad, tr[1] + pad, tr[2] - pad, tr[1] + pad + row_h], "目录", "search_group");
            let list_r = [tr[0] + pad / 2.0, tr[1] + pad + row_h, tr[2] - pad / 2.0, tr[3] - pad];
            if !outline.is_empty() {
                let content_h = outline.len() as f32 * row_h;
                ui.scroll(id("toc_scroll"), list_r, content_h, |ui, top| {
                    for (i, item) in outline.iter().enumerate() {
                        let y = list_r[1] + i as f32 * row_h - top;
                        if y + row_h < list_r[1] || y > list_r[3] {
                            continue;
                        }
                        let indent = "  ".repeat(usize::from(item.depth.min(4)));
                        let label = format!("{indent}{}  p.{}", item.title, item.page + 1);
                        ui.button_as(id("toc_item").child(i), [list_r[0], y, list_r[2], y + row_h], None, &label, "list_item", Flags::default());
                    }
                });
            } else if !marks.is_empty() {
                let content_h = marks.len() as f32 * row_h;
                ui.scroll(id("toc_scroll"), list_r, content_h, |ui, top| {
                    for (i, m) in marks.iter().enumerate() {
                        let y = list_r[1] + i as f32 * row_h - top;
                        if y + row_h < list_r[1] || y > list_r[3] {
                            continue;
                        }
                        let label = format!("摘录 · 第 {} 页", m.page + 1);
                        ui.button_as(id("toc_mark").child(i), [list_r[0], y, list_r[2], y + row_h], None, &label, "list_item", Flags::default());
                    }
                });
            } else {
                ui.label([list_r[0] + pad / 2.0, list_r[1] + pad, list_r[2] - pad / 2.0, list_r[1] + pad + row_h], "该 PDF 未内嵌目录", "input_hint");
            }
        }

        // 6) 选区正上方浮出的 MarginNote 动作条：[●黄 ●绿 ●蓝 ●粉 ●紫] [摘] [注]
        self.bar_rect = None;
        if let Some(sel) = self.sel.as_ref()
            && let Some(rc_page) = shown.get(sel.page as usize)
            && let Some(sz_page) = sizes.get(sel.page as usize)
            && !sel.rects.is_empty()
        {
            let mut bb = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
            for x in &sel.rects {
                let sr = rect_on(*rc_page, *sz_page, *x);
                bb[0] = bb[0].min(sr[0]);
                bb[1] = bb[1].min(sr[1]);
                bb[2] = bb[2].max(sr[2]);
                bb[3] = bb[3].max(sr[3]);
            }
            let dot = 18.0 * d;
            let dot_gap = 6.0 * d;
            let act_w = 34.0 * d;
            let act_h = 28.0 * d;
            let bar_pad = 8.0 * d;
            let bar_w = bar_pad * 2.0 + PALETTE.len() as f32 * dot + (PALETTE.len() - 1) as f32 * dot_gap + 10.0 * d + act_w * 2.0 + 6.0 * d;
            let bar_h = act_h + bar_pad * 2.0;
            let cx = (bb[0] + bb[2]) / 2.0;
            let bx = (cx - bar_w / 2.0).clamp(area[0] + 8.0 * d, (area[2] - bar_w - 8.0 * d).max(area[0] + 8.0 * d));
            let above_y = bb[1] - bar_h - 8.0 * d;
            let by = if above_y >= top_bar_h + 4.0 * d { above_y } else { (bb[3] + 8.0 * d).min(f.win[1] - bar_h - 68.0 * d) };
            let bar = [bx, by, bx + bar_w, by + bar_h];
            self.bar_rect = Some(bar);
            ui.surface(id("sel_bar"), bar, "page_pen");

            let mut x = bx + bar_pad;
            let cy = by + bar_h / 2.0;
            for (ci, name) in PALETTE.iter().enumerate() {
                let dr = [x, cy - dot / 2.0, x + dot, cy + dot / 2.0];
                let selected = self.excerpt_color == *name;
                let grow = ui.hit(id("sel_color").child(ci), dr, "color_dot", Flags::default(), Cursor::Hand).padding * d;
                let drawn = [dr[0] - grow, dr[1] - grow, dr[2] + grow, dr[3] + grow];
                let c = palette_rgba(theme, name, r.mark);
                ui.prims([Prim::Fill { rect: drawn, radius: dot / 2.0 + grow, corner: 1.0, color: c.0 }]);
                if selected {
                    let ring = [dr[0] - 2.0 * d, dr[1] - 2.0 * d, dr[2] + 2.0 * d, dr[3] + 2.0 * d];
                    let ink = theme.ui_style("button", &[]).title.color.0;
                    let mut p = Vec::new();
                    kb_scene::pencil::ring(&mut p, ring, (dot / 2.0) + 2.0 * d, 1.0, ink, 1.5 * d);
                    ui.prims(p);
                }
                x += dot + dot_gap;
            }
            x += 4.0 * d;
            let take_r = [x, cy - act_h / 2.0, x + act_w, cy + act_h / 2.0];
            let note_r = [take_r[2] + 6.0 * d, take_r[1], take_r[2] + 6.0 * d + act_w, take_r[3]];
            ui.icon_button_as(id("take"), take_r, Icon::Quote, "square_button", Flags::default());
            ui.icon_button_as(id("note"), note_r, Icon::Pencil, "square_button", Flags::default());
            // 两颗只有图标，停一会儿在钮上方出名字（同工具条的名字签）。
            let tag_gap = theme.ui_style("toolbar_note", &[]).padding * d;
            for (k, (rect, name)) in [(take_r, &r.take), (note_r, &r.note)].into_iter().enumerate() {
                ui.hover_tag(id("act_tag").child(k), rect, [(rect[0] + rect[2]) / 2.0, rect[1] - tag_gap], name, "toolbar_tag", &mut self.measure);
            }
        }

        // 7) 荧光笔 / 画笔二级样式面板（再次点击/双击工具按钮时出现在底栏正上方）
        self.style_pop_rect = None;
        let btn = ui.size("toolbar_tool");
        let pad = theme.ui_style("page_pen", &[]).padding * d;
        let dock_w = pad + DOCK_TOOLS as f32 * (btn[0] + pad);
        let dock_h = btn[1] + pad * 2.0;
        let dock_x = (area[0] + area[2] - dock_w) / 2.0;
        let dock_y = area[3] - dock_h - theme.ui.page.bar_gap * d;
        let dock = [dock_x, dock_y, dock_x + dock_w, dock_y + dock_h];
        self.dock_rect = Some(dock);

        if let Some(pop_tool) = self.style_pop {
            let (cur_col, cur_sz) = if pop_tool == ReadTool::Highlighter { (&self.hl_color, self.hl_size) } else { (&self.pen_color, self.pen_size) };
            let dot = 20.0 * d;
            let dg = 8.0 * d;
            let pw = 216.0 * d;
            let ph = 78.0 * d;
            let px = (dock_x + dock_w / 2.0 - pw / 2.0).clamp(area[0] + 8.0 * d, (area[2] - pw - 8.0 * d).max(area[0] + 8.0 * d));
            let py = dock_y - ph - 8.0 * d;
            let pr = [px, py, px + pw, py + ph];
            self.style_pop_rect = Some(pr);
            ui.surface(id("style_pop"), pr, "page_pen");

            // 上行：5 色点
            let row_w = PALETTE.len() as f32 * dot + (PALETTE.len() - 1) as f32 * dg;
            let mut cx = px + (pw - row_w) / 2.0;
            let cy = py + 12.0 * d + dot / 2.0;
            for (ci, name) in PALETTE.iter().enumerate() {
                let dr = [cx, cy - dot / 2.0, cx + dot, cy + dot / 2.0];
                let grow = ui.hit(id("pop_color").child(ci), dr, "color_dot", Flags::default(), Cursor::Hand).padding * d;
                let drawn = [dr[0] - grow, dr[1] - grow, dr[2] + grow, dr[3] + grow];
                let c = palette_rgba(theme, name, r.mark);
                ui.prims([Prim::Fill { rect: drawn, radius: dot / 2.0 + grow, corner: 1.0, color: c.0 }]);
                if cur_col == name {
                    let ring = [dr[0] - 2.0 * d, dr[1] - 2.0 * d, dr[2] + 2.0 * d, dr[3] + 2.0 * d];
                    let ink = theme.ui_style("button", &[]).title.color.0;
                    let mut out = Vec::new();
                    kb_scene::pencil::ring(&mut out, ring, dot / 2.0 + 2.0 * d, 1.0, ink, 1.5 * d);
                    ui.prims(out);
                }
                cx += dot + dg;
            }
            // 下行：细 / 中 / 粗 3 档
            let bw = 54.0 * d;
            let bh = 26.0 * d;
            let bg = 8.0 * d;
            let bw_all = 3.0 * bw + 2.0 * bg;
            let mut bx = px + (pw - bw_all) / 2.0;
            let by = py + ph - bh - 10.0 * d;
            for (wi, (wlabel, wval)) in WIDTHS.iter().enumerate() {
                let on = (cur_sz - *wval).abs() < 0.05;
                ui.button_as(id("pop_width").child(wi), [bx, by, bx + bw, by + bh], None, wlabel, "chip", Flags { selected: on, disabled: false });
                bx += bw + bg;
            }
        }

        // 8) 正下方 5 颗悬浮工具：框选截图 · T 文字标注 · 荧光笔 · 画笔 · 橡皮擦
        ui.surface(id("dock"), dock, "page_pen");
        let cell = |k: usize| {
            let x = dock[0] + pad + k as f32 * (btn[0] + pad);
            [x, dock[1] + pad, x + btn[0], dock[1] + pad + btn[1]]
        };
        let is_on = |t: ReadTool| Flags { selected: self.tool == t, disabled: false };
        ui.icon_button_as(id("tool_crop"), cell(0), Icon::Frame, "toolbar_tool", is_on(ReadTool::Crop));
        ui.tool_button(id("tool_text"), cell(1), Icon::Text, "toolbar_tool", "toolbar_tint", is_on(ReadTool::TextNote));
        let hc = cell(2);
        let (hx, hy) = ((hc[0] + hc[2]) / 2.0, (hc[1] + hc[3]) / 2.0);
        let [hdx, hdy, hw] = r.hl_icon;
        let hl_icon = vec![Prim::Line {
            points: vec![[hx - hdx * d, hy + hdy * d], [hx + hdx * d, hy - hdy * d]],
            color: hl_cur_rgba.alpha(r.hl_alpha[1]),
            width: hw * d,
        }];
        ui.stroke_button(id("tool_hl"), hc, "toolbar_tool", hl_icon, is_on(ReadTool::Highlighter));
        let pc = cell(3);
        let (px0, py0) = ((pc[0] + pc[2]) / 2.0, (pc[1] + pc[3]) / 2.0);
        let [pdx0, pdx1, pdy, pw] = r.pen_icon;
        let pen_icon = vec![Prim::Line {
            points: vec![
                [px0 - pdx0 * d, py0 + pdy * d],
                [px0 - pdx1 * d, py0 - pdy * d],
                [px0 + pdx1 * d, py0 + pdy * d],
                [px0 + pdx0 * d, py0 - pdy * d],
            ],
            color: pen_cur_rgba.0,
            width: pw * d,
        }];
        ui.stroke_button(id("tool_pen"), pc, "toolbar_tool", pen_icon, is_on(ReadTool::Pen));
        ui.icon_button_as(id("tool_eraser"), cell(4), Icon::Eraser, "toolbar_tool", is_on(ReadTool::Eraser));

        // 正在输入的 T 文字标注底框
        if let Some(td) = &self.text_draft {
            ui.surface(id("text_draft_bg"), td.rect, "chat_input");
        }

        // 指针：分屏右缘是左右箭头；书页上的摘录框是手，选字是 I 形，拿着别的工具是十字（栏、面板上的钮前面都报过了）。
        if self.dragging_edge || self.on_edge {
            ui.cursor_hold(Cursor::ResizeEw);
        } else if let Some(p) = over.filter(|&p| p[1] > top_bar_h && !self.on_overlay(p))
            && let Some(rc) = shown.iter().find(|rc| contains(**rc, p))
        {
            let cursor = match self.tool {
                ReadTool::Select if self.mark_hits.iter().any(|(m, _)| contains(*m, p)) => Cursor::Hand,
                ReadTool::Select | ReadTool::TextNote => Cursor::Text,
                _ => Cursor::Cross,
            };
            ui.cursor_over(*rc, cursor);
        }

        ui.claim(area);
        let busy = self.area.sweep() | self.flashing.sweep();
        if flash.is_some_and(|(_, p)| p >= 1.0) {
            self.flash = None;
        }
        Drawn { busy, visible, requests, crop: crop_job, search_query: self.want_search.take() }
    }

    fn commit_text_draft(&mut self, td: TextDraft, rev: u64, requests: &mut Vec<Request>) {
        let text = td.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let anchor = PageAnchor { note: self.book.id, at: At::Pdf { page: td.page }, home: [0.0, 0.0] };
        let pts = vec![[f64::from(td.at[0]), f64::from(td.at[1]), 1.0], [f64::from(td.at[0] + 1.0), f64::from(td.at[1]), 1.0]];
        requests.push(Request::Draw(json!({
            "brush": "pen",
            "color": self.pen_color,
            "size": self.pen_size,
            "note": text,
            "points": pts,
            "page": anchor,
        })));
        self.pending_draw.push((rev, InkStroke {
            page: td.page,
            highlighter: false,
            color: self.pen_color.clone(),
            size: self.pen_size,
            label: Some(text),
            points: vec![td.at, [td.at[0] + 1.0, td.at[1]]],
        }));
    }

    /// egui 输入框：书内搜索输入 & 书页 T 文字标注输入。
    pub fn field(&mut self, ctx: &egui::Context, f: &PageIn, requests: &mut Vec<Request>) {
        if self.search.open
            && let Some(rect) = self.search.input_rect
        {
            let before = self.search.query.clone();
            let resp = line_field(ctx, "read_book_search", rect, f.theme, f.dpr, "chat_target_find", |ui, size| {
                ui.add_sized(size, bare(egui::TextEdit::singleline(&mut self.search.query)))
            });
            if std::mem::take(&mut self.search.fresh) {
                crate::egui_layer::grab(&resp);
            }
            if self.search.query != before {
                let q = self.search.query.trim().to_string();
                if q.is_empty() {
                    self.search.hits.clear();
                    self.search.submitted.clear();
                } else if q != self.search.submitted {
                    self.search.submitted = q.clone();
                    self.want_search = Some(q);
                }
            }
            if resp.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !self.search.hits.is_empty() {
                self.step_search(1);
                crate::egui_layer::grab(&resp);
            }
        }
        if let Some(td) = self.text_draft.as_mut() {
            let rect = td.rect;
            let resp = line_field(ctx, "read_text_note", rect, f.theme, f.dpr, "chat_input", |ui, size| {
                ui.add_sized(size, bare(egui::TextEdit::singleline(&mut td.text).hint_text("输入文字标注，回车确认…")))
            });
            if std::mem::take(&mut td.fresh) {
                crate::egui_layer::grab(&resp);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                if let Some(done) = self.text_draft.take() {
                    self.commit_text_draft(done, f.snap.rev, requests);
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.text_draft = None;
            }
        }
    }

    fn step_search(&mut self, delta: isize) {
        if self.search.hits.is_empty() {
            return;
        }
        let n = self.search.hits.len() as isize;
        self.search.index = ((self.search.index as isize + delta).rem_euclid(n)) as usize;
        if let Some(h) = self.search.hits.get(self.search.index) {
            self.goto = Some((h.page, h.rects.clone()));
        }
    }

    /// 处理顶栏、底栏、二级样式面板、选区动作条、目录、搜索按钮点击。
    pub fn handle(&mut self, events: &[Event], snap: &Snapshot, outline: &[OutlineItem], marks: &[Mark]) -> Handled {
        let mut out = Handled { back: false, excerpt: None, crop: None, open_board: false, focus_card: self.clicked_mark.take() };
        for e in events {
            let Event::Clicked(i) = *e else { continue };
            if i == id("back") {
                out.back = true;
            } else if i == id("board_open") {
                out.open_board = true;
            } else if i == id("toc") {
                self.toc_open = !self.toc_open;
            } else if i == id("search") {
                self.search.open = !self.search.open;
                if self.search.open {
                    self.search.fresh = true;
                } else {
                    self.search.hits.clear();
                }
            } else if i == id("search_prev") {
                self.step_search(-1);
            } else if i == id("search_next") {
                self.step_search(1);
            } else if i == id("search_close") {
                self.search.open = false;
                self.search.hits.clear();
            } else if i == id("tool_crop") {
                self.style_pop = None;
                self.tool = if self.tool == ReadTool::Crop { ReadTool::Select } else { ReadTool::Crop };
            } else if i == id("tool_text") {
                self.style_pop = None;
                self.tool = if self.tool == ReadTool::TextNote { ReadTool::Select } else { ReadTool::TextNote };
            } else if i == id("tool_hl") {
                if self.tool == ReadTool::Highlighter {
                    self.style_pop = if self.style_pop == Some(ReadTool::Highlighter) { None } else { Some(ReadTool::Highlighter) };
                } else {
                    self.tool = ReadTool::Highlighter;
                    self.style_pop = None;
                }
            } else if i == id("tool_pen") {
                if self.tool == ReadTool::Pen {
                    self.style_pop = if self.style_pop == Some(ReadTool::Pen) { None } else { Some(ReadTool::Pen) };
                } else {
                    self.tool = ReadTool::Pen;
                    self.style_pop = None;
                }
            } else if i == id("tool_eraser") {
                self.style_pop = None;
                self.tool = if self.tool == ReadTool::Eraser { ReadTool::Select } else { ReadTool::Eraser };
            } else if i == id("take") {
                let (ex, cr) = self.trigger_excerpt(snap, false);
                out.excerpt = ex;
                out.crop = cr;
            } else if i == id("note") {
                let (ex, cr) = self.trigger_excerpt(snap, true);
                out.excerpt = ex;
                out.crop = cr;
            } else {
                for (ci, name) in PALETTE.iter().enumerate() {
                    if i == id("sel_color").child(ci) {
                        self.excerpt_color = (*name).to_string();
                    } else if i == id("pop_color").child(ci) {
                        if self.style_pop == Some(ReadTool::Highlighter) {
                            self.hl_color = (*name).to_string();
                        } else if self.style_pop == Some(ReadTool::Pen) {
                            self.pen_color = (*name).to_string();
                        }
                    }
                }
                for (wi, &(_, wval)) in WIDTHS.iter().enumerate() {
                    if i == id("pop_width").child(wi) {
                        if self.style_pop == Some(ReadTool::Highlighter) {
                            self.hl_size = wval;
                        } else if self.style_pop == Some(ReadTool::Pen) {
                            self.pen_size = wval;
                        }
                    }
                }
                for (oi, item) in outline.iter().enumerate() {
                    if i == id("toc_item").child(oi) {
                        self.goto = Some((item.page, Vec::new()));
                    }
                }
                for (mi, m) in marks.iter().enumerate() {
                    if i == id("toc_mark").child(mi) {
                        self.goto = Some((m.page, m.rects.clone()));
                    }
                }
            }
        }
        out
    }
}

/// MarginNote 风格文字摘录：半透明彩色高亮条 + 底部细彩线（回跳时按 p 从左到右平滑扫过）。
fn color_highlight(items: &mut Vec<Prim>, theme: &Theme, col: Rgba, rows: &[Rect], p: f32, d: f32) {
    let total: f32 = rows.iter().map(|s| (s[2] - s[0]).max(0.0)).sum();
    let mut left = total * p.clamp(0.0, 1.0);
    for s in rows {
        if left <= 0.0 {
            break;
        }
        let len = (s[2] - s[0]).max(0.0).min(left);
        left -= len;
        let r = [s[0], s[1], s[0] + len, s[3]];
        items.push(Prim::Fill { rect: r, radius: theme.ui_style("read_mark", &[]).radius * d, corner: 1.0, color: col.alpha(0.28) });
        items.push(Prim::Line { points: vec![[r[0], r[3]], [r[2], r[3]]], color: col.alpha(0.85), width: 1.4 * d });
    }
}

/// MarginNote 风格框选摘录：半透明彩色底 + 清晰的实线圆角彩色框（回跳时微亮强调）。
fn color_box(items: &mut Vec<Prim>, theme: &Theme, col: Rgba, s: Rect, p: f32, d: f32) {
    let fill_a = if p < 1.0 { 0.28 } else { 0.14 };
    items.push(Prim::Fill { rect: s, radius: theme.ui_style("read_tip", &[]).radius * d, corner: 1.0, color: col.alpha(fill_a) });
    let mut ring = Vec::new();
    kb_scene::pencil::ring(&mut ring, s, theme.ui_style("read_tip", &[]).radius * d, 1.0, col.alpha(0.88), 1.6 * d);
    items.extend(ring);
}

/// 点 p 到线段 ab 的最短距离（PDF 点）。
fn point_to_seg(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 1e-6 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - (a[0] + dx * t)).hypot(p[1] - (a[1] + dy * t))
}

/// 橡皮擦：收集该页上任意线段距离点击/拖动位置 `radius`（PDF 点）以内的持久化手绘、荧光笔或文字标注 id。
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::Stroke;
    use kb_ui::{Input, UiState};

    use super::*;

    /// 打开新书或停在第 1 页不翻页时，`resume` 回来后第一帧就会记一次 `Request::Reading(Some((book, 1)))`，后续帧不重复发。
    #[test]
    fn opening_book_on_page_one_records_reading_once_without_flipping() {
        use crate::{layers::{self, Pass}, page::Nav};

        let theme = kb_theme::load(&[]).expect("内置主题");
        let snap = Arc::new(Snapshot::default());
        let input = Input::default();
        let f = crate::shots::page_in(&theme, &snap, &input, (1280, 800, 1.0));
        let pass = Pass { theme: &theme, input: &input, dpr: 1.0, now: 0.0, reduced: true, win: f.win, search: None, zen: true, peek: false };
        let sizes = [[600.0, 800.0], [600.0, 800.0]];
        let layers = HashMap::new();

        for initial in [None, Some(1)] {
            let mut r = Reading::new(Book { id: Id(7), title: "测试书".into(), file: "files/b.pdf".into() });
            let (mut state, mut nav) = (UiState::default(), Nav::new());
            // `readings` 还没回来前不提前记第 1 页（免得盖掉旧进度）。
            let (drawn, _) = layers::run(&pass, &mut state, &mut nav, |ui| r.frame(ui, &f, &sizes, &layers, &[], &[]));
            assert!(drawn.requests.is_empty());

            r.resume(initial);
            // 收到二次 `readings` 回包（例如写回后的回包）不会重置进度。
            r.resume(Some(2));

            let (drawn, _) = layers::run(&pass, &mut state, &mut nav, |ui| r.frame(ui, &f, &sizes, &layers, &[], &[]));
            assert_eq!(drawn.requests.len(), 1);
            assert!(matches!(drawn.requests[0], Request::Reading(Some((Id(7), 1)))));

            // 停在同一页继续画帧不会重复发 `Request::Reading`。
            let (drawn, _) = layers::run(&pass, &mut state, &mut nav, |ui| r.frame(ui, &f, &sizes, &layers, &[], &[]));
            assert!(drawn.requests.is_empty());
        }
    }

    /// P0-11：PDF 橡皮擦按点到线段距离命中（快速直线荧光笔中段也能擦中），且严格隔离页码与书本。
    #[test]
    fn pdf_eraser_hits_stroke_segments_and_isolates_pages() {
        let book = Id(10);
        let mut st = Stroke::new(Id(1), Id(0), "highlighter", vec![[0.0, 100.0, 1.0], [200.0, 100.0, 1.0]]);
        st.page = Some(PageAnchor { note: book, at: At::Pdf { page: 1 }, home: [0.0, 0.0] });
        let snap = Snapshot { strokes: [(st.id, st)].into(), ..Snapshot::default() };

        let mut hit = HashSet::new();
        hit_pdf_strokes(&snap, book, 1, [100.0, 104.0], 10.0, &mut hit);
        assert!(hit.contains(&Id(1)));

        let mut other_page = HashSet::new();
        hit_pdf_strokes(&snap, book, 0, [100.0, 100.0], 10.0, &mut other_page);
        assert!(other_page.is_empty());

        let mut far = HashSet::new();
        hit_pdf_strokes(&snap, book, 1, [100.0, 130.0], 10.0, &mut far);
        assert!(far.is_empty());
    }
}
