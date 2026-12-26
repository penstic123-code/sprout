//! 阅读页的状态：工具、笔迹、选区、搜索、读到哪，以及 `Reading` 本身（只存数据；怎么摆在 place.rs、怎么画在 view.rs、怎么响应在 input.rs）。

use std::collections::{HashMap, HashSet};

use kb_domain::Id;
use kb_motion::Motion;
use kb_reader::SearchHit;
use kb_scene::draw::Rect;
use serde_json::Value;

use super::*;
use crate::{
    measure::Measure,
    ops::Request,
};

/// 荧光笔 / 画笔的 3 档粗细（名称与倍数）；`Reading` 里存的是档的序号。
pub(super) const WIDTHS: [(&str, f32); 3] = [("细", 0.65), ("中", 1.0), ("粗", 1.6)];
/// 开书时荧光笔、画笔、摘录的默认色（色板名）和粗细档（中）。
const HL_COLOR: &str = "sun";
const PEN_COLOR: &str = "coral";
const EXCERPT_COLOR: &str = "sun";
const DEFAULT_WIDTH: usize = 1;

/// 右侧配哪块白板（读书专属白板 / 主白板 / 其它任意白板或子白板）。
#[derive(Clone, PartialEq, Eq)]
pub enum BoardTarget {
    Book,
    Main,
    Board { id: Id, name: String },
}

impl BoardTarget {
    pub fn label<'a>(&'a self, snap: &'a kb_domain::Snapshot) -> &'a str {
        match self {
            BoardTarget::Book => "本书白板",
            BoardTarget::Main => kb_domain::board::main_name(snap),
            BoardTarget::Board { name, .. } => name.as_str(),
        }
    }
}

/// 正下方 5 颗悬浮阅读工具；默认态 `Select` 不高亮任何按钮（在有文字的 PDF 上拖即选字）。
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadTool {
    Select,
    Crop,
    TextNote,
    Highlighter,
    Pen,
    Eraser,
}

pub(super) const DOCK_TOOLS: usize = 5;

/// 页上手绘 / 荧光笔 / 文字批注（存 PDF 页面坐标，随滚动和缩放保持对齐；持久化走 `draw` / `erase` 命令与 `PageAnchor::Pdf`）。
#[derive(Clone)]
pub(super) struct InkStroke {
    pub(super) page: u32,
    pub(super) highlighter: bool,
    pub(super) color: String,
    pub(super) size: f32,
    pub(super) label: Option<String>,
    pub(super) points: Vec<[f32; 2]>,
}

/// 正在书页上输入的 T 文字标注框（PDF 页面坐标 + 草稿文字）。
pub(super) struct TextDraft {
    pub(super) page: u32,
    pub(super) at: [f32; 2],
    pub(super) text: String,
    pub(super) fresh: bool,
    /// Esc 按在页面层：下一帧输入框当"收尾"存掉（页面层这时拿不到快照版本，存草稿要它）。
    pub(super) ending: bool,
    pub(super) rect: Rect,
}

pub(super) struct Drag {
    pub(super) page: u32,
    pub(super) from: [f32; 2],
    pub(super) start: [f32; 2],
    pub(super) tool: ReadTool,
}

pub(super) struct Sel {
    pub(super) page: u32,
    pub(super) rects: Vec<[f32; 4]>,
    pub(super) cfi: Option<String>,
    pub(super) text: String,
    pub(super) quote: String,
    pub(super) cropped: bool,
}

/// 框选摘录需要文档线程裁剪高清 PNG 截图后再发给命令线程建卡。
pub struct CropJob {
    pub copy_intent: Option<crate::paste::ImageIntent>,
    pub page: u32,
    pub rect: [f32; 4],
    pub args: Value,
    pub open_note: bool,
    pub tag: u64,
}

/// 书内搜索状态。
#[derive(Default)]
pub(super) struct BookSearch {
    pub(super) open: bool,
    pub(super) query: String,
    pub(super) submitted: String,
    pub(super) fresh: bool,
    pub(super) hits: Vec<SearchHit>,
    pub(super) index: usize,
    pub(super) input_rect: Option<Rect>,
    pub(super) panel_rect: Option<Rect>,
}

/// 读到哪（design/reading.md 第 3 节）：进书先等命令线程回上次那页（回来之前不记，免得拿第 1 页盖掉它），
/// 页码出来后滚过去并记一次当前页（刷新 `reading.at`，只读第 1 页不翻页也算读过）；之后页码一变就记一次。
pub(super) enum Place {
    Asking,
    Resume(u32),
    /// 记过的页码；0 = 还没记过。
    At(u32),
}

pub struct Reading {
    pub book: Book,
    pub(super) is_epub: bool,
    pub(in crate::read_page) font_step: i8,
    pub(in crate::read_page) current_cfi: Option<String>,
    pub(super) page_jump: Option<crate::egui_layer::LineEdit>,
    pub(super) pages_rect: Option<Rect>,
    pub(super) place: Place,
    pub full: bool,
    /// 左右翻页模式（false = 连续竖滚，true = 左右单页居中翻页）。
    pub paged: bool,
    /// 左右翻页模式下当前页（从 0 数）。
    pub current_page: u32,
    pub(super) last_current: u32,
    pub(super) page_count: usize,
    pub(super) wheel_accum: f32,
    pub(super) sync_scroll_to_page: Option<u32>,
    pub(super) turn_rects: [Option<Rect>; 2],
    /// 可拖拽调整的分屏比例（0.26..=1.0）；未拖过时取主题默认 `r.split`。
    pub(super) split: Option<f32>,
    pub(super) dragging_edge: bool,
    pub(super) on_edge: bool,
    /// 当前阅读工具（默认 Select = 浏览器式选字，5 颗底栏钮切换 框选 / T文字标注 / 荧光笔 / 画笔 / 橡皮擦）。
    pub(super) tool: ReadTool,
    /// 荧光笔与画笔的当前颜色（主题色板名）与粗细档（`WIDTHS` 的序号）；点开二级面板可调。
    pub(super) hl_color: String,
    pub(super) hl_width: usize,
    pub(super) pen_color: String,
    pub(super) pen_width: usize,
    /// 二级样式面板开着哪一种（Highlighter 或 Pen）。
    pub(super) style_pop: Option<ReadTool>,
    pub(super) style_pop_rect: Option<Rect>,
    /// 摘录颜色（MarginNote 风格 5 色点，默认暖黄 sun）。
    pub(super) excerpt_color: String,
    pub(super) palette_open: bool,
    pub(super) excerpt_hsv: Option<[f32; 3]>,
    /// 正在书页上输入的 T 文字标注。
    pub(super) text_draft: Option<TextDraft>,
    /// 书内搜索状态与目录抽屉状态。
    pub(super) search: BookSearch,
    pub(super) toc_open: bool,
    pub(super) toc_rect: Option<Rect>,
    /// 书页上已存笔迹按页的索引（快照版本, 页 → 笔迹 id）；快照没换版不重建。
    pub(super) ink: Option<(u64, HashMap<u32, Vec<Id>>)>,
    pub(super) live_stroke: Option<InkStroke>,
    pub(super) pending_draw: Vec<(u64, InkStroke)>,
    pub(super) erasing: HashSet<Id>,
    pub(super) pending_erase: Vec<(u64, HashSet<Id>)>,
    pub(super) dock_rect: Option<Rect>,
    /// 右侧白板选择：本书专属白板 / 主白板 / 任意子白板。
    pub target: BoardTarget,
    /// 默认主白板区域名（由 `ReadPage` 从设置同步）。
    pub(in crate::read_page) main_board: String,
    pub(super) scroll: f32,
    pub(super) area: Motion<[f32; 4]>,
    pub(super) drag: Option<Drag>,
    pub(super) sel: Option<Sel>,
    pub(super) carry: super::carry::Carry,
    pub(in crate::read_page) hide_header: bool,
    /// 「选中即摘」开着：松开文字选区就摘（excerpt.rs `picks`）。开关记在设置里，ReadPage 开书时交进来。
    pub pick: bool,
    /// 选区正上方浮条矩形（按在上面不算重新选字）。
    pub(super) bar_rect: Option<Rect>,
    /// 书页上已有摘录标注的屏幕命中区（点击可定位对应白板卡片）。
    pub(super) mark_hits: Vec<(Rect, Id)>,
    pub(super) clicked_mark: Option<Id>,
    /// 回跳：等页尺寸到了再滚过去；那一笔重写一遍。
    pub(super) goto: Option<(u32, Vec<[f32; 4]>)>,
    pub(super) flash: Option<Id>,
    pub(super) flashing: Motion<f32>,
    pub(super) measure: Measure,
    /// 本帧需要发往文档线程的书内搜索查询。
    pub(super) want_search: Option<String>,
}

/// 这一帧画完的结果：还要不要接着画、看得见的页（要文字层）、本帧产生的持久化请求。
pub struct Drawn {
    pub busy: bool,
    /// 本帧由「选中即摘」摘了一张（状态条说「已摘」带撤销）。
    pub picked: bool,
    pub visible: Vec<u32>,
    pub requests: Vec<Request>,
    pub crop: Option<CropJob>,
    pub search_query: Option<String>,
}

/// 顶栏 / 工具栏 / 原文点击结果。
pub struct Handled {
    pub copy_text: Option<String>,
    pub back: bool,
    pub excerpt: Option<(Request, bool)>,
    /// 点了顶栏「选中即摘」：新的开关值（ReadPage 记进设置）。
    pub pick: Option<bool>,
    pub crop: Option<CropJob>,
    /// 点击顶栏「本书白板」：开关右侧分屏白板。
    pub open_board: bool,
    /// 点击原文彩色标注框：在白板上定位并高亮对应摘录卡。
    pub focus_card: Option<Id>,
    /// 点击顶栏「按摘录出卡」：打开聊天并用选中摘录卡片向 AI 提问生成闪卡。
    pub ai_cards: bool,
    /// 点击顶栏 `A-` / `A+` 后新的 EPUB 字号步进档。
    pub font_step: Option<i8>,
}

impl Reading {
    pub fn new(book: Book) -> Self {
        let is_epub = book.file.to_ascii_lowercase().ends_with(".epub");
        Self {
            book,
            is_epub,
            font_step: 0,
            current_cfi: None,
            page_jump: None,
            pages_rect: None,
            place: Place::Asking,
            full: false,
            paged: false,
            current_page: 0,
            last_current: 0,
            page_count: 0,
            wheel_accum: 0.0,
            sync_scroll_to_page: None,
            turn_rects: [None, None],
            split: None,
            dragging_edge: false,
            on_edge: false,
            tool: ReadTool::Select,
            hl_color: HL_COLOR.into(),
            hl_width: DEFAULT_WIDTH,
            pen_color: PEN_COLOR.into(),
            pen_width: DEFAULT_WIDTH,
            style_pop: None,
            style_pop_rect: None,
            excerpt_color: EXCERPT_COLOR.into(),
            palette_open: false,
            excerpt_hsv: None,
            text_draft: None,
            search: BookSearch::default(),
            toc_open: false,
            toc_rect: None,
            ink: None,
            live_stroke: None,
            pending_draw: Vec::new(),
            erasing: HashSet::new(),
            pending_erase: Vec::new(),
            dock_rect: None,
            target: BoardTarget::Book,
            main_board: "main".into(),
            scroll: 0.0,
            area: Motion::default(),
            drag: None,
            sel: None,
            carry: Default::default(),
            hide_header: false,
            pick: false,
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
        if self.full { 1.0 } else { self.split.unwrap_or(default).clamp(SPLIT_MIN, 1.0) }
    }

    /// 开关右侧分屏白板（铺满 / 分屏）；若此前把缝拖到右侧边缘折成铺满，切回分屏时恢复默认分屏比例。
    pub fn set_full(&mut self, full: bool) {
        self.full = full;
        if !full && self.split.is_some_and(|s| s >= FULL_AT) {
            self.split = None;
        }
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

    /// 关搜索条：查询、已交出的查询、命中一起清（再开是一条空的，不留旧字和旧数）。所有关法都走这里。
    pub(super) fn close_search(&mut self) {
        self.search = BookSearch::default();
        self.want_search = None;
    }

    /// 阅读页里的分层 Esc：先关文字标注框 / 跳页框 / 二级样式面板 / 搜索栏 / 目录抽屉 → 再清选区 → 再退回默认选字 → 返回 false 退回书架。
    pub fn escape(&mut self) -> bool {
        if self.cancel_carry() { return true; }
        if std::mem::take(&mut self.palette_open) { return true; }
        if let Some(td) = self.text_draft.as_mut() {
            td.ending = true;
            return true;
        }
        if self.page_jump.take().is_some() {
            return true;
        }
        if self.style_pop.take().is_some() {
            return true;
        }
        if self.search.open {
            self.close_search();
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

    /// 回跳到这张摘录：滚到那一页、那几个矩形，标记重写一遍；若刚开书还在等/待恢复旧进度，改为停在目标页防止异步回包拽回旧页。
    pub fn goto(&mut self, node: Id, page: u32, rects: Vec<[f32; 4]>) {
        self.goto = Some((page, rects));
        self.flash = Some(node);
        self.flashing = Motion::default();
        if matches!(self.place, Place::Asking | Place::Resume(_)) {
            self.place = Place::At(page + 1);
        }
    }

    /// 切到指定 0 起始页码（供跳页与字号重排保持段落位置使用，不闪黄光）。
    pub(in crate::read_page) fn jump_to_page(&mut self, page: u32) {
        if matches!(self.place, Place::Asking | Place::Resume(_)) {
            self.place = Place::At(page + 1);
        }
        if self.paged {
            self.current_page = page;
        } else {
            self.sync_scroll_to_page = Some(page);
        }
        self.sel = None;
        self.drag = None;
    }

    pub(in crate::read_page) fn active_page_idx(&self) -> u32 {
        if self.paged { self.current_page } else { self.last_current.saturating_sub(1) }
    }

    /// 当前可用于 `Ctrl+C` 复制的选中纯文本。
    pub(in crate::read_page) fn copy_text(&self) -> Option<&str> {
        self.sel.as_ref().filter(|s| !s.cropped && !s.text.is_empty()).map(|s| s.text.as_str())
    }
}
