//! 编辑页（design/editor.md「编辑页」）：一篇笔记（doc.rs）+ 纸的屏幕矩形 → 图元。只读；块模型是 kb-domain markdown.rs 的 `Block` 列表，不再解析。
//! 版面引擎不知道页在屏幕哪儿：给它纸此刻的矩形和停下来的矩形（版心宽按后者算，长成整页的过渡里字不重排），它排版、画、报内容多高和关系名字的位置。
//! 纸放哪由 layout.rs `paper` 一处决定；纸的面取这张卡的卡面（`page_face`），尺寸、影、圆角是 [ui.page_paper]（sheet.rs 画）。
//! 从上往下：标题、元信息（head.rs）→ 正文块（blocks.rs，照片在 photo.rs）→ 关系（relations.rs）；沉浸时正文在纸底淡出（`fade`，状态行坐在这条带里，kb-app 画）。
//! 正文不预先折行：每块的字交给调用方的 `Wrap`（kb-app 用 kb-text 真排，和渲染器画字、编辑时点字同一份排版）定高、取每行，页里不估宽。
//! 编辑（design/editor.md「所见即所得的编辑」）：调用方给一份 `Overlay`——正在改的几块盖在原来那几块上；
//! 选区、光标、组字下划线是调用方用 kb-text 算好的矩形，这里只画。每块正文那段字的排法记进 `Drawn::slots`，调用方点字、放光标按它排，和画的一致。

pub mod blocks;
pub mod doc;
pub mod head;
pub mod ink;
pub mod layout;
pub mod photo;
pub mod relations;

use std::{cell::{Cell, RefCell}, collections::BTreeSet, sync::Arc};

use kb_domain::{Id, markdown::{Block, Kind}};
use kb_theme::{Decor, Lod, NodeStyle, PageEdit, PagePrint, PageRule, PageText, Rgba, TextStyle, Theme};

use crate::{
    draw::{Align, Color, Paint, Point, Prim, Rect, Span, Text},
    painter::Painter,
    pencil::Pen,
    sheet,
    skins,
};

pub use doc::Doc;
/// 行内片段 → 文字 + 行内样式：和卡片正文同一份（content.rs）。
pub use crate::content::styled;

/// 这一帧的纸。屏幕物理像素。
pub struct Sheet<'a> {
    /// 纸此刻在哪（过渡中是卡片和整页之间）。
    pub rect: Rect,
    /// 纸停下来在哪：版心宽按它算。
    pub settled: Rect,
    pub mode: Mode,
    /// 往下翻了多少。
    pub scroll: f32,
    /// 纸上内容的透明度（长成整页时淡入）。
    pub alpha: f32,
    pub dpr: f32,
    /// 窗口高：看不见的块只量不画；竖照片的高按它收。
    pub screen_h: f32,
    /// 正在编辑的几块（没在编辑是 None）。
    pub edit: Option<&'a Overlay>,
    /// 折叠起来的列表项下标（盖上编辑之后的顺序，None = 全部展开）。
    pub folded: Option<&'a BTreeSet<usize>>,
    /// 指针在纸上的位置（屏幕物理像素）：展开的折叠折角只在鼠标移到该块上时显示。
    pub pointer: Option<[f32; 2]>,
    /// 音频波形与当前播放状态（编辑页 / 聚焦看内的音频条按它画播放/暂停与进度条）。
    pub sounds: crate::skins::Sounds<'a>,
}

/// 纸是哪一种：沉浸编辑页（铺满）、阅读页留的一半、白板上的聚焦看（kb-app focus_view.rs）。
/// 聚焦看是同一份排版画成一张放大的卡：纸取这张卡的卡片级样子、字取 [ui.focus_text]，不画元信息、关系和纸底淡出，内容多高卡多高。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Full,
    Half,
    Focus,
}

/// 跨块选区中某块（或标题）的选区底：整块按每行铺满，或部分选中的矩形列表（排版单位）。
#[derive(Clone, Debug)]
pub enum BlockSel {
    Full,
    Rects(Vec<Rect>),
}

/// 编辑中的几块盖在 doc.blocks[first..first + count] 上（count 是 0 就是插在 first 前面）；标题也换成编辑中的字。
pub struct Overlay {
    pub first: usize,
    pub count: usize,
    pub blocks: Vec<Block>,
    /// 编辑中的标题（空就画灰的"无标题"，Theme::shown_title）。
    pub title: String,
    /// 光标在 blocks 里的第几块（None = 在标题里），和它的样子。
    pub at: Option<usize>,
    pub caret: Caret,
    /// 跨块选区中大标题的选区底（光标不在标题里时生效）。
    pub title_sel: Option<BlockSel>,
    /// 跨块选区中除光标块之外被选中的块：(盖上编辑后的页块序号, 选区底)。
    pub block_sels: Vec<(usize, BlockSel)>,
}

/// 光标那块的字：kb-text 排出来的几组矩形，排版单位、相对这段字的左上角（这里乘系统缩放、加上字的位置）。
pub struct Caret {
    pub caret: Rect,
    /// 闪烁的这一刻亮着（kb-app page_typing.rs 按 [ui.page_edit] blink 算）。
    pub lit: bool,
    pub selection: Vec<Rect>,
    pub compose: Vec<Rect>,
    /// 露出来的 Markdown 符号在这段字里的字节范围（kb-domain markdown_reveal.rs），画成 [ui.page_edit] marker。
    pub faint: Vec<std::ops::Range<usize>>,
}

/// 页上正文怎么折行：调用方交给 kb-text 真排。返回这段字的高和每行（上沿、下沿、字宽），排版单位、相对这段字的左上角。
pub trait Wrap {
    fn wrap(&mut self, t: &Text) -> (f32, Arc<[[f32; 3]]>);
    /// 带另色下划线（`Span::line`，自动链接）的各段字占的框：（第几个这样的段，框），排版单位。和 wrap 同一次排版（kb-text 缓存）。
    fn marks(&mut self, t: &Text) -> Arc<[(usize, [f32; 4])]>;
}

/// 每块在折叠视图中的状态：被折叠父项藏住（Hidden），或可见（Visible(Some(已折叠) | None 不可折)）。
/// 折叠规则全程序只此一份：编辑页绘制（`paint`）与按键跳转（kb-app `page_edit::Session`）共用，一次 O(n) 算完。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoldState {
    Hidden,
    Visible(Option<bool>),
}

pub fn fold_states(blocks: &[(&Kind, u8)], folded: Option<&BTreeSet<usize>>) -> Vec<FoldState> {
    #[derive(Clone, Copy)]
    enum Skip {
        Item(u8),
        Heading(u8),
        Para(u8),
    }
    let mut skip: Option<Skip> = None;
    let mut out = Vec::with_capacity(blocks.len());
    for (i, &(kind, indent)) in blocks.iter().enumerate() {
        match skip {
            Some(Skip::Heading(lvl)) => {
                if !matches!(kind, Kind::Heading(l2) if *l2 <= lvl) {
                    out.push(FoldState::Hidden);
                    continue;
                }
                skip = None;
            }
            Some(Skip::Item(parent_d)) => {
                if matches!(kind, Kind::Item { depth, .. } if *depth > parent_d) {
                    out.push(FoldState::Hidden);
                    continue;
                }
                skip = None;
            }
            Some(Skip::Para(parent_d)) => {
                if *kind == Kind::Para && indent > parent_d {
                    out.push(FoldState::Hidden);
                    continue;
                }
                skip = None;
            }
            None => {}
        }
        let fold = match *kind {
            Kind::Heading(lvl) if blocks.get(i + 1).is_some_and(|(nk, _)| !matches!(nk, Kind::Heading(l2) if *l2 <= lvl)) => {
                let collapsed = folded.is_some_and(|f| f.contains(&i));
                if collapsed {
                    skip = Some(Skip::Heading(lvl));
                }
                Some(collapsed)
            }
            Kind::Item { depth, .. } if blocks.get(i + 1).is_some_and(|(nk, _)| matches!(nk, Kind::Item { depth: d2, .. } if *d2 > depth)) => {
                let collapsed = folded.is_some_and(|f| f.contains(&i));
                if collapsed {
                    skip = Some(Skip::Item(depth));
                }
                Some(collapsed)
            }
            Kind::Para if blocks.get(i + 1).is_some_and(|(nk, ni)| **nk == Kind::Para && *ni > indent) => {
                let collapsed = folded.is_some_and(|f| f.contains(&i));
                if collapsed {
                    skip = Some(Skip::Para(indent));
                }
                Some(collapsed)
            }
            _ => None,
        };
        out.push(FoldState::Visible(fold));
    }
    out
}

/// 页上的一块（盖上编辑之后的顺序）来自哪儿。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Doc(usize),
    Edit(usize),
}

/// 一块正文那段字画在哪、怎么排（第 i 块，盖上编辑之后的顺序）。
pub struct Slot {
    pub block: usize,
    /// 这块从上到下占的屏幕 y（不含块前的空）。
    pub rows: [f32; 2],
    pub text: Text,
}

/// 页上一块热区点了做什么。同一点上几种热区重叠时谁先，由用的人（kb-app page_typing.rs）按种类挑，不看存放顺序。
#[derive(Clone)]
pub enum PageHit {
    /// 可折叠列表项的折角 / 圆点（页上第几块）：切换折叠。
    Fold(usize),
    /// 待办方框（页上第几块）：切换完成态。
    Check(usize),
    /// 图片 / 音视频块右上角删除钮（页上第几块）：删掉这块。
    PhotoDel(usize),
    /// 原始文档中的图片块，及默认显示宽度。
    Picture(usize, f32),
    /// 音频 / 视频附件块（库内相对路径，媒体类型）：播放 / 暂停 / 打开。
    Open(std::sync::Arc<str>, kb_domain::media::Media),
    /// 音频附件块内进度条（库内相对路径）：点击或横向拖动跳转进度。
    Seek(std::sync::Arc<str>),
}

pub struct Drawn {
    /// 内容从纸顶算起多高（含上下留白）：滚动的上限按它。
    pub height: f32,
    /// 关系里每个名字的屏幕矩形和它的笔记（点了打开那张卡）。
    pub links: Vec<(Rect, Id)>,
    /// 正文里认出的别的卡的标题：屏幕框和那张卡（点了跳过去，和 links 同一条路）。
    pub marks: Vec<(Rect, Id)>,
    /// 看得见的块的正文那段字。
    pub slots: Vec<Slot>,
    /// h1–h3 标题：（离内容顶多远，标题字），滚动位置条的刻度和点了去哪（kb-ui rail.rs）。
    pub heads: Vec<(f32, String)>,
    /// 大标题那段字（点标题、标题里的光标按它排）；block 不用。
    pub head: Option<Slot>,
    /// 点击热区（屏幕矩形，点了做什么）：折叠、待办方框、删图、音视频附件、音频进度条。
    pub hits: Vec<(Rect, PageHit)>,
}

/// 一栏字往下排要的东西：主题的三组值、纸的样式、版心的左边和宽（屏幕像素）。
pub struct Col<'a> {
    pub t: &'a PageText,
    pub r: &'a PageRule,
    pub print: &'a PagePrint,
    pub paper: &'a NodeStyle,
    /// 引文竖条的色：区域色，卡没摆在有色板的区域里就是墨。
    pub bar: Rgba,
    pub x: f32,
    pub w: f32,
    pub d: f32,
    pub screen_h: f32,
    pub edit: &'a PageEdit,
    /// 正文折行（kb-text）。
    pub wrap: RefCell<&'a mut dyn Wrap>,
    /// 正在画的这块有光标：画光标、选区、组字下划线。
    pub field: Option<&'a Caret>,
    /// 跨块选区中这块（没有光标，但被跨块选中）的选区底。
    pub extra_sel: Option<&'a BlockSel>,
    /// 正在画的这块的正文那段字（body 记下，paint 收走）。
    pub slot: Cell<Option<Text>>,
    /// 正在画的这块若可折叠，它的点击热区（blocks 记下，paint 收走）。
    pub fold: Cell<Option<Rect>>,
    /// 正在画的这块若是待办，方框的点击热区（blocks 记下，paint 收走）。
    pub check: Cell<Option<Rect>>,
    /// 正在画的这块若是图片/音视频，删除钮的点击热区（photo 记下，paint 收走）。
    pub photo_del: Cell<Option<Rect>>,
    pub picture: Cell<Option<(Rect, f32)>>,
    /// 正在画的这块若是音视频，整块（或音频顶行/播放钮）的点击热区（photo 记下，paint 收走）。
    pub media_open: Cell<Option<(Rect, std::sync::Arc<str>, kb_domain::media::Media)>>,
    /// 正在画的这块若是音频，进度条的点击/拖动热区（photo 记下，paint 收走）。
    pub audio_seek: Cell<Option<(Rect, std::sync::Arc<str>)>>,
    /// 音频波形与当前播放进度状态。
    pub sounds: crate::skins::Sounds<'a>,
    /// 指针位置（屏幕物理像素）：展开态的折角、图片删除钮仅在鼠标悬停该块时画。
    pub pointer: Option<[f32; 2]>,
    /// 正在画的这块里认出的别的卡的标题（Doc::mentions 这块那份；有光标的块是空：打字时字在变，不画也不点）。
    pub mentions: Cell<&'a [(std::ops::Range<usize>, Id)]>,
    /// 画出来的关键词的屏幕框和它的卡（body 记下，paint 收走）：点了跳过去。
    pub marks: RefCell<Vec<(Rect, Id)>>,
}

/// 聚焦看文字样式：沿用 `focus_text` 的阅读字号与行高基准，按卡片字号档（`s`/`l`）等比缩放，
/// 且文字前景色统一取自卡片解析出的 `paper`（含深色卡与黑板粉笔反白），绝不把深底卡画成黑字。
fn focus_text(theme: &Theme, paper: &NodeStyle) -> PageText {
    let base = theme.resolve(std::iter::once(theme.node.get(Lod::Card)));
    let tk = paper.title.size / base.title.size.max(1.0);
    let bk = paper.body.size / base.body.size.max(1.0);
    let mut t = theme.ui.focus_text.clone();
    for (dst, scale) in [(&mut t.title, tk), (&mut t.heading, bk), (&mut t.body, bk), (&mut t.quote, bk), (&mut t.code, bk), (&mut t.done, bk), (&mut t.small, bk)] {
        dst.size *= scale;
    }
    t.rel.size *= bk;
    ink_of(&mut t, paper);
    t
}

/// 深色卡面：字比底亮。
fn dark(paper: &NodeStyle) -> bool {
    let sum = |c: Rgba| c.0[0] + c.0[1] + c.0[2];
    sum(paper.title.color) > sum(paper.fill)
}

/// 页上用的这张卡的纸：深色卡面上"比纸深一点"的底（代码块、表头）和列表记号按这张卡的纸色和墨色重算，免得浅底浅字、深底深点。
fn page_paper(theme: &Theme, doc: &Doc) -> NodeStyle {
    let mut paper = focus_face(theme, doc);
    if dark(&paper) {
        paper.fill2 = paper.fill.mix(paper.title.color, theme.ui.page.dark_shade);
        paper.rule.color = paper.tag.color;
    }
    paper
}

/// 纸的墨色：字色统一取自这张卡解析出的 `paper`（深色卡、黑板粉笔反白都跟着变），沉浸页、聚焦看共用，字号不动。
fn ink_of(t: &mut PageText, paper: &NodeStyle) {
    for (dst, color) in [(&mut t.title, paper.title.color), (&mut t.heading, paper.title.color), (&mut t.body, paper.body.color), (&mut t.quote, paper.body.color), (&mut t.code, paper.body.color), (&mut t.done, paper.tag.color), (&mut t.small, paper.tag.color)] {
        dst.color = color;
    }
    // 相关链接保留主题蓝色；深色卡片（如黑板，字比底亮）上往浅色混一档保证可读。
    if dark(paper) {
        t.rel.color = t.rel.color.mix(paper.title.color, 0.5);
    }
}

/// 聚焦看编辑光标与符号色：跟随卡片纸面的解析墨色，深色卡与黑板卡均清晰可见。
fn focus_edit(theme: &Theme, paper: &NodeStyle) -> PageEdit {
    let mut e = theme.ui.page_edit.clone();
    e.ink = paper.title.color;
    e.marker = paper.tag.color;
    // 选区底在深色卡面上改成往墨色推的深一档（浅底配浅字看不清）。
    if dark(paper) {
        e.selection = paper.fill.mix(paper.title.color, theme.ui.page.dark_select);
    }
    e
}

/// 聚焦看透明无纸卡的兜底底色：落在深色父白板（如黑板）内时用父白板底色托住白字，否则用标准纸色托住深字。
fn focus_face(theme: &Theme, doc: &Doc) -> NodeStyle {
    let mut face = doc.paper;
    if face.fill.0[3] <= 0.0 {
        face.fill = doc.backdrop.unwrap_or_else(|| theme.ui_style("page_paper", &[]).fill);
    }
    face
}

/// 沉浸页 / 半页的纸：尺寸、影、圆角取 [ui.page_paper]，面（底色、第二色、纹样）取这张卡的卡面（同一份 `doc.paper`，和白板上的卡、聚焦看一个来源）。
fn page_face(theme: &Theme, doc: &Doc) -> NodeStyle {
    let mut face = theme.ui_style("page_paper", &[]);
    let card = focus_face(theme, doc);
    (face.fill, face.fill2, face.fill_mode, face.surface) = (card.fill, card.fill2, card.fill_mode, card.surface);
    face
}

/// 聚焦看里装饰给正文让出的 `(左偏, 顶偏)`（屏幕像素）：色带占顶、行号槽占左、引号占半个带高。画装饰和算笔迹原点（`ink_frame`）都用这一份。
fn focus_inset(face: &NodeStyle, doc: &Doc, d: f32) -> (f32, f32) {
    let band = (face.band * d).max(0.0);
    if band < 1.0 {
        return (0.0, 0.0);
    }
    let has = |x: Decor| doc.skin.decor.contains(&x);
    let part = |on: bool, v: f32| if on { v } else { 0.0 };
    (part(has(Decor::Gutter), band), part(has(Decor::Band), band) + part(has(Decor::QuoteMark), band / 2.0))
}

/// 聚焦看复用卡片的装饰（色带、行号槽、引号、角标贴纸），返回给正文让出的 `(左偏, 顶偏)`（屏幕像素）。
fn paint_focus_decor(p: &mut Painter, doc: &Doc, rect: Rect, face: &NodeStyle, radius: f32, d: f32) -> (f32, f32) {
    let band = (face.band * d).max(0.0);
    let pad = face.padding * d;
    let (extra_left, extra_top) = focus_inset(face, doc, d);
    if band >= 1.0 {
        if doc.skin.decor.contains(&Decor::Band) {
            p.out.push(Prim::Fill { rect: [rect[0], rect[1], rect[2], rect[1] + band], radius: 0.0, corner: 1.0, color: face.fill2.alpha(p.opacity) });
        }
        if doc.skin.decor.contains(&Decor::Gutter) {
            let x = rect[0] + band;
            p.out.push(Prim::Fill { rect: [rect[0], rect[1], x, rect[3]], radius: 0.0, corner: 1.0, color: face.fill2.alpha(p.opacity) });
            let w = face.stroke.width * d;
            if w > 0.0 {
                p.out.push(Prim::Line { points: vec![[x, rect[1]], [x, rect[3]]], color: face.stroke.color.alpha(p.opacity), width: w });
            }
        }
        if doc.skin.decor.contains(&Decor::QuoteMark) {
            let ts = TextStyle { size: band / d, line_height: 1.0, color: face.accent, opacity: 1.0, ..face.body };
            p.text("\u{201C}", &ts, rect[0] + extra_left + pad, rect[1] + extra_top - band / 2.0 + pad / 2.0, band, Align::Start, 1.0);
        }
    }
    if let Some(m) = doc.skin.mark.as_ref() {
        let geo = skins::Geo { w: rect[2] - rect[0], h: rect[3] - rect[1], k: d, pad, band, rect, r: radius };
        skins::mark::paint(p, &geo, m);
    }
    (extra_left, extra_top)
}

/// 页上笔迹的坐标系（kb-app page_ink.rs 记笔迹和画笔迹用，kb-scene card_ink.rs 在白板卡上画同一批笔迹用）。
/// 笔迹点相对挂点，挂点 home 是相对 `origin`（版心左边、标题顶，屏幕像素）的页面单位；一个页面单位 = `unit` 屏幕像素。
/// 页面单位以沉浸页的正文行高为准：聚焦看的字比沉浸页大（卡片级字号放大），unit 按两边正文行高的比缩，
/// 这样同一笔画在哪个视图里，离字的位置和大小都一样；白板卡再按卡上正文行高换算（card_ink.rs）。
pub struct InkFrame {
    /// 版心左边、标题顶（已减去滚动）。
    pub origin: [f32; 2],
    /// 版心宽（屏幕像素）。
    pub col_w: f32,
    pub unit: f32,
}

/// 纸 rect（过渡中的位置）、settled_w（纸停下来的宽，版心按它算）、scroll、d。排字（`paint`）用的版心和标题顶就是这一份。
pub fn ink_frame(theme: &Theme, doc: &Doc, mode: Mode, rect: Rect, settled_w: f32, scroll: f32, d: f32) -> InkFrame {
    let face = if mode == Mode::Focus { focus_face(theme, doc) } else { page_face(theme, doc) };
    let (extra_left, extra_top) = if mode == Mode::Focus { focus_inset(&face, doc, d) } else { (0.0, 0.0) };
    let (left, w) = layout::column(theme, settled_w, mode, d);
    let x = rect[0] + left.max(extra_left + face.padding * d);
    let col_w = (w - (x - (rect[0] + left)).max(0.0)).max(1.0);
    let r = &theme.ui.page;
    let pad_top = match mode {
        Mode::Full => r.pad[1],
        Mode::Half => r.half_top,
        Mode::Focus => theme.ui.focus.pad[1],
    };
    let scale = if mode == Mode::Focus { theme.ui.page_text.body.line(1.0) / focus_text(theme, &doc.paper).body.line(1.0) } else { 1.0 };
    InkFrame { origin: [x, rect[1] - scroll + pad_top * d + extra_top], col_w, unit: d * scale }
}

/// photos：每张照片（页上第几块）从上到下占的屏幕 y，调用方拿去定拖进来的图插在哪；传进来的是上一帧那份，清空重填（不每帧分配）。
pub fn paint(out: &mut Vec<Prim>, theme: &Theme, doc: &Doc, s: &Sheet, wrap: &mut dyn Wrap, photos: &mut Vec<(usize, [f32; 2])>) -> Drawn {
    paint_scaled(out, theme, doc, s, wrap, photos, None)
}

/// 拖动手柄时临时改一张照片的排版，松手后才写 Markdown。
pub fn paint_scaled(out: &mut Vec<Prim>, theme: &Theme, doc: &Doc, s: &Sheet, wrap: &mut dyn Wrap, photos: &mut Vec<(usize, [f32; 2])>, preview: Option<(usize, f32)>) -> Drawn {
    let d = s.dpr;
    let paper = page_paper(theme, doc);
    let mut face = match s.mode {
        Mode::Focus => focus_face(theme, doc),
        _ => page_face(theme, doc),
    };
    // 字和光标都用这张卡的墨色：聚焦看按卡的字号档放大，沉浸页字号取 [ui.page_text]。
    let text = if s.mode == Mode::Focus {
        focus_text(theme, &paper)
    } else {
        let mut t = theme.ui.page_text.clone();
        ink_of(&mut t, &paper);
        t
    };
    let text = &text;
    let focus_e = focus_edit(theme, &paper);
    let edit_rule = &focus_e;
    // 横线 / 方格的间距按页上正文的行高。
    (face.body.size, face.body.line_height) = (text.body.size, text.body.line_height);
    if s.mode == Mode::Half {
        face.shadow2 = theme.ui.page.half_shadow;
    }
    let mut p = Painter::new(out, theme, d, d, doc.seed, 1.0, [s.rect[0], s.rect[1]]);
    if s.mode == Mode::Focus {
        crate::decor::tab(p.out, &face.hl, s.rect, d, s.alpha);
    }
    // 纹样的相位从标题顶起量、跟着页滚（纸本身不动）。
    let frame = ink_frame(theme, doc, s.mode, s.rect, s.settled[2] - s.settled[0], s.scroll, d);
    sheet::paint_at(&mut p, s.rect, &face, face.fill, [frame.origin[0] - s.rect[0], frame.origin[1] - s.rect[1]]);
    let radius = sheet::radius(&face, d, s.rect);
    if s.mode == Mode::Focus && face.stroke.width > 0.0 && face.stroke.color.0[3] > 0.0 {
        let w = face.stroke.width * d;
        let pen = crate::pencil::Pen { pencil: &theme.pencil, color: face.stroke.color.alpha(s.alpha), width: w, dpr: d, seed: doc.seed };
        let h = w / 2.0;
        let r = s.rect;
        pen.border(p.out, [r[0] + h, r[1] + h, r[2] - h, r[3] - h], (radius - h).max(0.0), d, false, face.stroke.dash.0);
    }
    p.out.push(Prim::Clip { rect: s.rect, radius, corner: sheet::corner(face.corner, radius, s.rect, p.corner_min) });
    p.opacity = s.alpha;

    if s.mode == Mode::Focus {
        paint_focus_decor(&mut p, doc, s.rect, &face, radius, d);
    }

    let r = &theme.ui.page;
    let mut col = Col { t: text, r, print: &theme.ui.page_print, paper: &paper, bar: doc.region.as_ref().and_then(|r| r.1).unwrap_or(paper.rule.color), x: frame.origin[0], w: frame.col_w, d, screen_h: s.screen_h, edit: edit_rule, wrap: RefCell::new(wrap), field: None, extra_sel: None, slot: Cell::new(None), fold: Cell::new(None), check: Cell::new(None), photo_del: Cell::new(None), picture: Cell::new(None), media_open: Cell::new(None), audio_seek: Cell::new(None), sounds: s.sounds, pointer: s.pointer, mentions: Cell::new(&[]), marks: RefCell::default() };
    let top = s.rect[1] - s.scroll;
    let vis = [s.rect[1].max(0.0), s.rect[3].min(s.screen_h)];
    let (pad_top, pad_bottom) = match s.mode {
        Mode::Full => (r.pad[1], r.bottom),
        Mode::Half => (r.half_top, r.bottom),
        Mode::Focus => (theme.ui.focus.pad[1], theme.ui.focus.pad[1]),
    };
    let mut y = frame.origin[1];
    // 标题：编辑中就画编辑中的字，光标在标题里就画光标；它那段字的排法记进 head（点标题、放光标按它）。
    let title = s.edit.map_or(doc.title.as_str(), |o| o.title.as_str());
    col.field = s.edit.filter(|o| o.at.is_none()).map(|o| &o.caret);
    col.extra_sel = s.edit.filter(|o| o.at.is_some()).and_then(|o| o.title_sel.as_ref());
    let mut title_h = 0.0;
    let head_y = y;
    y += place(&mut p, vis, y, |p, y| {
        let (h, t) = head::paint(p, &col, doc, title, s.mode, y);
        title_h = t;
        h
    });
    let head = col.slot.take().map(|text| Slot { block: usize::MAX, rows: [head_y, head_y + title_h], text });
    // 盖上编辑之后的块：编辑中的几块没有照片（图片块不进编辑）。
    let shown: Vec<(&Block, Source)> = match s.edit {
        None => doc.blocks.iter().enumerate().map(|(i, b)| (b, Source::Doc(i))).collect(),
        Some(o) => {
            let tail = (o.first + o.count).min(doc.blocks.len());
            let before = doc.blocks[..o.first].iter().enumerate().map(|(i, b)| (b, Source::Doc(i)));
            let edit = o.blocks.iter().enumerate().map(|(i, b)| (b, Source::Edit(i)));
            let after = doc.blocks[tail..].iter().enumerate().map(|(i, b)| (b, Source::Doc(tail + i)));
            before.chain(edit).chain(after).collect()
        }
    };
    let mut prev = None;
    let mut slots = Vec::new();
    let mut heads = Vec::new();
    let mut hits = Vec::new();
    let fold_input: Vec<(&Kind, u8)> = shown.iter().map(|(b, _)| (&b.kind, b.indent)).collect();
    let states = fold_states(&fold_input, s.folded);
    photos.clear();
    for ((i, &(b, src)), state) in shown.iter().enumerate().zip(states) {
        let FoldState::Visible(fold) = state else { continue };
        y += blocks::gap(r, prev, &b.kind) * d;
        let photo = match src {
            Source::Doc(k) => doc.photos.get(&k),
            Source::Edit(_) => None,
        };
        let scaled = preview.and_then(|(index, scale)| match src {
            Source::Doc(k) if index == k => Some(doc::Photo { scale, ..photo?.clone() }),
            _ => None,
        });
        let photo = scaled.as_ref().or(photo);
        let table = match src {
            Source::Doc(k) => doc.tables.get(&k),
            Source::Edit(_) => None,
        };
        col.field = s.edit.filter(|o| o.at.is_some_and(|a| src == Source::Edit(a))).map(|o| &o.caret);
        col.extra_sel = s.edit.filter(|_| col.field.is_none()).and_then(|o| o.block_sels.iter().find(|(idx, _)| *idx == i).map(|(_, sel)| sel));
        col.mentions.set(match src {
            Source::Doc(k) if col.field.is_none() => doc.mentions.get(&k).map_or(&[], Vec::as_slice),
            _ => &[],
        });
        if let Kind::Heading(1..=3) = b.kind {
            heads.push((y - top - pad_top * d, b.plain()));
        }
        let h = place(&mut p, vis, y, |p, y| blocks::paint(p, &col, b, y, photo, table, fold));
        // 看得见的块才有热区。
        let seen = y + h >= vis[0] && y <= vis[1];
        for (rect, hit) in [
            col.picture.take().and_then(|(r, w)| match src {
                Source::Doc(k) => Some((r, PageHit::Picture(k, w))),
                _ => None,
            }),
            col.fold.take().map(|r| (r, PageHit::Fold(i))),
            col.check.take().map(|r| (r, PageHit::Check(i))),
            col.photo_del.take().map(|r| (r, PageHit::PhotoDel(i))),
            col.media_open.take().map(|(r, src, kind)| (r, PageHit::Open(src, kind))),
            col.audio_seek.take().map(|(r, src)| (r, PageHit::Seek(src))),
        ]
        .into_iter()
        .flatten()
        {
            if seen {
                hits.push((rect, hit));
            }
        }
        if let Some(text) = col.slot.take() {
            slots.push(Slot { block: i, rows: [y, y + h], text });
        } else if photo.is_some() {
            photos.push((i, [y, y + h]));
        }
        y += h;
        prev = Some(&b.kind);
    }
    let mut links = Vec::new();
    if s.mode != Mode::Focus {
        y += place(&mut p, vis, y, |p, y| relations::paint(p, &col, &doc.relations, y, &mut links));
    }
    if s.mode == Mode::Full {
        edge_fade(p.out, s.rect, r, d, face.fill.0);
    }
    p.out.push(Prim::Unclip);
    let marks = col.marks.take();
    Drawn { height: y - top + pad_bottom * d, links, marks, slots, heads, head, hits }
}

/// 聚焦看卡片翻面后的背面：沿用同一张纸和边框，顶部写"关联卡片"，下方列与这张卡相连的卡片（点了切换过去）。
/// 返回（关联卡片点击热区列表，连接区底边屏幕 y，供调用方在连接展示区域下方摆「添加连接」按钮）。
pub fn paint_back(out: &mut Vec<Prim>, theme: &Theme, doc: &Doc, s: &Sheet, wrap: &mut dyn Wrap) -> (Vec<(Rect, Id)>, f32) {
    let d = s.dpr;
    let face = focus_face(theme, doc);
    let mut p = Painter::new(out, theme, d, d, doc.seed, 1.0, [s.rect[0], s.rect[1]]);
    crate::decor::tab(p.out, &face.hl, s.rect, d, s.alpha);
    sheet::paint(&mut p, s.rect, &face, face.fill);
    let radius = sheet::radius(&face, d, s.rect);
    if face.stroke.width > 0.0 && face.stroke.color.0[3] > 0.0 {
        let w = face.stroke.width * d;
        let pen = crate::pencil::Pen { pencil: &theme.pencil, color: face.stroke.color.alpha(s.alpha), width: w, dpr: d, seed: doc.seed };
        let h = w / 2.0;
        let r = s.rect;
        pen.border(p.out, [r[0] + h, r[1] + h, r[2] - h, r[3] - h], (radius - h).max(0.0), d, false, face.stroke.dash.0);
    }
    p.out.push(Prim::Clip { rect: s.rect, radius, corner: sheet::corner(face.corner, radius, s.rect, p.corner_min) });
    p.opacity = s.alpha;

    let r = &theme.ui.page;
    let (left, w) = layout::column(theme, s.settled[2] - s.settled[0], Mode::Focus, d);
    let mut t = focus_text(theme, &doc.paper);
    // 背面连接区放大到正文同档字号，类别词（属于 / 相关 / 被提到）和空提示跟着一起放大。
    t.small.size = t.rel.size;
    let edit_rule = focus_edit(theme, &doc.paper);
    let col = Col { t: &t, r, print: &theme.ui.page_print, paper: &face, bar: doc.region.as_ref().and_then(|x| x.1).unwrap_or(face.rule.color), x: s.rect[0] + left, w, d, screen_h: s.screen_h, edit: &edit_rule, wrap: RefCell::new(wrap), field: None, extra_sel: None, slot: Cell::new(None), fold: Cell::new(None), check: Cell::new(None), photo_del: Cell::new(None), picture: Cell::new(None), media_open: Cell::new(None), audio_seek: Cell::new(None), sounds: s.sounds, pointer: s.pointer, mentions: Cell::new(&[]), marks: RefCell::default() };
    let mut y = s.rect[1] - s.scroll + theme.ui.focus.pad[1] * d;
    if let Some(src) = &doc.source {
        y += text(&mut p, "来源", &t.heading, col.x, y, col.w);
        y += r.block_gap * d;
        y += text(&mut p, src, &t.small, col.x, y, col.w);
        y += r.body_gap * d;
    }
    let count: usize = doc.relations.iter().map(|g| g.items.len()).sum();
    let heading = if count > 0 { format!("关联卡片 · {count}") } else { "关联卡片".into() };
    y += text(&mut p, &heading, &t.heading, col.x, y, col.w);
    let mut links = Vec::new();
    if doc.relations.is_empty() {
        y += r.block_gap * d;
        y += text(&mut p, "暂无相连卡片", &t.small, col.x, y, col.w);
    } else {
        y += relations::paint(&mut p, &col, &doc.relations, y, &mut links);
    }
    p.out.push(Prim::Unclip);
    (links, y)
}

/// 纸底的淡出带：离纸底 fade[0] 到 fade[1] 从透明渐到纸色，再往下整块纸色盖住正文（纸是实色，盖一层纸色就是正文淡没）。
fn edge_fade(out: &mut Vec<Prim>, rect: Rect, r: &PageRule, d: f32, face: Color) {
    let [from, to] = [rect[3] - r.fade[0] * d, rect[3] - r.fade[1] * d];
    let clear = [face[0], face[1], face[2], 0.0];
    let ring = vec![[rect[0], from], [rect[2], from], [rect[2], to], [rect[0], to]];
    out.push(Prim::Area { rings: vec![ring], paint: Paint::Linear { from: [rect[0], from], to: [rect[0], to], stops: [(0.0, clear), (1.0, face)] } });
    out.push(Prim::Fill { rect: [rect[0], to, rect[2], rect[3]], radius: 0.0, corner: 1.0, color: face });
}

/// 先量 f 画出来多高，落在可见范围里才真画（看不见的块不出图元，长文章也只出一屏的量）。
fn place(p: &mut Painter, vis: [f32; 2], y: f32, mut f: impl FnMut(&mut Painter, f32) -> f32) -> f32 {
    p.dry = true;
    let h = f(p, y);
    p.dry = false;
    if y + h >= vis[0] && y <= vis[1] {
        f(p, y);
    }
    h
}

/// 块的正文那段字（带加粗、斜体、双链下划线）：不预先折行，交给 `Wrap`（kb-text）真排定高，记进 c.slot。
/// 有光标的块先铺选区、再字、再组字下划线和光标。返回高度和每行（排版单位，见 `Wrap`），待办的划线按它画。
#[allow(clippy::too_many_arguments)]
pub(crate) fn body(p: &mut Painter, c: &Col, s: &str, spans: &[Span], ts: &TextStyle, x: f32, y: f32, w: f32) -> (f32, Arc<[[f32; 3]]>) {
    let mut t = raw(p, s, spans, ts, x, y, w);
    // 行内代码（等宽且非斜体公式）垫一层桌面色胶囊；删除线略淡；露出符号画淡。
    let code_bg = c.paper.fill2.alpha8(p.opacity);
    let strike_fg = c.t.done.color.alpha8(p.opacity);
    for sp in &mut t.spans {
        if sp.mono && !sp.italic && sp.bg.is_none() {
            sp.bg = Some(code_bg);
        }
        if sp.strike && sp.color.is_none() {
            sp.color = Some(strike_fg);
        }
    }
    // 认出的别的卡的标题：字不变，下面一道淡墨（字色乘主题 [global] mention），和卡面同一个样子（painter.rs styled_links）。
    let found: Vec<&(std::ops::Range<usize>, Id)> = c.mentions.get().iter().filter(|(r, _)| s.get(r.clone()).is_some()).collect();
    let mark = crate::painter::text_color(ts).alpha8(p.opacity * p.theme.global.mention);
    t.spans.extend(found.iter().map(|(r, _)| Span { range: r.clone(), bold: false, italic: false, underline: false, strike: false, mono: false, color: None, bg: None, line: Some(mark) }));
    if let Some(f) = c.field {
        let ink = Some(c.edit.marker.alpha8(p.opacity));
        t.spans.extend(f.faint.iter().map(|r| Span { range: r.clone(), bold: false, italic: false, underline: false, strike: false, mono: false, color: ink, bg: None, line: None }));
    }
    let (h, rows) = c.wrap.borrow_mut().wrap(&t);
    let k = p.k;
    let at = |r: Rect| [x + r[0] * k, y + r[1] * k, x + r[2] * k, y + r[3] * k];
    if !p.dry && !found.is_empty() {
        let boxes = c.wrap.borrow_mut().marks(&t);
        c.marks.borrow_mut().extend(boxes.iter().filter_map(|&(k, r)| Some((at(r), found.get(k)?.1))));
    }
    let e = c.edit;
    for r in c.field.iter().flat_map(|f| &f.selection) {
        fill(p, at(*r), 0.0, e.selection);
    }
    match c.extra_sel {
        Some(BlockSel::Full) => {
            for row in rows.iter() {
                if row[2] > 0.0 {
                    fill(p, at([0.0, row[0], row[2], row[1]]), 0.0, e.selection);
                }
            }
        }
        Some(BlockSel::Rects(rects)) => {
            for r in rects {
                fill(p, at(*r), 0.0, e.selection);
            }
        }
        None => {}
    }
    if !p.dry {
        p.out.push(Prim::Text(t.clone()));
    }
    if let Some(f) = c.field {
        for r in &f.compose {
            let r = at(*r);
            line(p, vec![[r[0], r[3]], [r[2], r[3]]], e.ink, e.compose * c.d);
        }
        if f.lit {
            let r = at(f.caret);
            fill(p, [r[0], r[1], r[0] + e.caret * c.d, r[3]], 0.0, e.ink);
        }
    }
    c.slot.set(Some(t));
    (h * k, rows)
}

/// 不预先折行的文字图元：折行交给 kb-text。
#[allow(clippy::too_many_arguments)]
pub(crate) fn raw(p: &Painter, s: &str, spans: &[Span], ts: &TextStyle, x: f32, y: f32, w: f32) -> Text {
    let font = if ts.font.0.is_empty() { p.font } else { ts.font.0 };
    Text {
        text: s.to_string(),
        font: font.to_string(),
        origin: [x, y],
        size: ts.size,
        weight: ts.weight,
        line_height: ts.line_height,
        max_width: w / p.k,
        max_lines: u32::MAX,
        align: Align::Start,
        color: p.fade(crate::painter::text_color(ts)),
        scale: p.k,
        stroke: ts.stroke,
        tracking: ts.tracking,
        spans: spans.to_vec(),
    }
}

/// 页上的字不截断：一段多长排多长。返回高度。
pub(crate) fn text(p: &mut Painter, s: &str, ts: &TextStyle, x: f32, y: f32, w: f32) -> f32 {
    p.text(s, ts, x, y, w, Align::Start, f32::INFINITY)
}

pub(crate) fn fill(p: &mut Painter, rect: Rect, radius: f32, c: Rgba) {
    if !p.dry {
        p.out.push(Prim::Fill { rect, radius, corner: 1.0, color: c.alpha(p.opacity) });
    }
}

/// 一圈几何线框（干净的纸边、方框，走 Pen::border 那一处）。
pub(crate) fn frame(p: &mut Painter, rect: Rect, c: Rgba, width: f32) {
    if !p.dry {
        Pen { pencil: p.pencil, color: c.alpha(p.opacity), width, dpr: p.dpr, seed: p.seed }.border(p.out, rect, 0.0, p.k, false, [0.0, 0.0]);
    }
}

pub(crate) fn line(p: &mut Painter, points: Vec<Point>, c: Rgba, width: f32) {
    if !p.dry {
        p.out.push(Prim::Line { points, color: c.alpha(p.opacity), width });
    }
}
