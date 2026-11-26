//! 编辑页（design/editor.md「编辑页」）：一篇笔记（doc.rs）+ 纸的屏幕矩形 → 图元。只读；块模型是 kb-domain markdown.rs 的 `Block` 列表，不再解析。
//! 版面引擎不知道页在屏幕哪儿：给它纸此刻的矩形和停下来的矩形（版心宽按后者算，长成整页的过渡里字不重排），它排版、画、报内容多高和关系名字的位置。
//! 纸放哪由 layout.rs `paper` 一处决定；纸本身是卡片那份纸（sheet.rs）。从上往下：路径、标题、元信息、短粗墨线（head.rs）→ 正文块（blocks.rs，照片在 photo.rs）→ 关系（relations.rs）。
//! 红只有一处：页里第一个引文的大引号（paint 里定一次），其余引号、待办的勾都是墨。
//! 编辑（design/editor.md「所见即所得的编辑」）：调用方给一份 `Overlay`——正在改的几块盖在原来那几块上，光标那块的字按 kb-text 真排（不预先折行），
//! 选区、光标、组字下划线是调用方用 kb-text 算好的矩形，这里只画。每块正文那段字的排法记进 `Drawn::slots`，调用方点字、放光标按它排，和画的一致。

pub mod blocks;
pub mod doc;
pub mod head;
pub mod layout;
pub mod photo;
pub mod relations;

use std::cell::Cell;

use kb_domain::{Id, markdown::{Block, Kind, Mark, Run}};
use kb_theme::{NodeStyle, PageEdit, PagePrint, PageRule, PageText, Rgba, TextStyle, Theme};

use crate::{
    draw::{Align, Color, Point, Prim, Rect, Span, Text},
    painter::Painter,
    pencil::Pen,
    sheet,
};

pub use doc::Doc;

/// 这一帧的纸。屏幕物理像素。
pub struct Sheet<'a> {
    /// 纸此刻在哪（过渡中是卡片和整页之间）。
    pub rect: Rect,
    /// 纸停下来在哪：版心宽按它算。
    pub settled: Rect,
    pub half: bool,
    /// 往下翻了多少。
    pub scroll: f32,
    /// 纸上内容的透明度（长成整页时淡入）。
    pub alpha: f32,
    pub dpr: f32,
    /// 窗口高：看不见的块只量不画；竖照片的高按它收。
    pub screen_h: f32,
    /// 正在编辑的几块（没在编辑是 None）。
    pub edit: Option<&'a Overlay>,
}

/// 编辑中的几块盖在 doc.blocks[first..first + count] 上（count 是 0 就是插在 first 前面）。
pub struct Overlay {
    pub first: usize,
    pub count: usize,
    pub blocks: Vec<Block>,
    /// 光标在 blocks 里的第几块，和它的样子。
    pub at: usize,
    pub caret: Caret,
}

/// 光标那块的字：kb-text 排出来的高和几组矩形，排版单位、相对这段字的左上角（这里乘系统缩放、加上字的位置）。
pub struct Caret {
    pub height: f32,
    pub caret: Rect,
    pub selection: Vec<Rect>,
    pub compose: Vec<Rect>,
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

pub struct Drawn {
    /// 内容从纸顶算起多高（含上下留白）：滚动的上限按它。
    pub height: f32,
    /// 关系里每个名字的屏幕矩形和它的笔记（点了打开那张卡）。
    pub links: Vec<(Rect, Id)>,
    /// 看得见的块的正文那段字。
    pub slots: Vec<Slot>,
}

/// 一栏字往下排要的东西：主题的三组值、纸的样式、版心的左边和宽（屏幕像素）。
pub struct Col<'a> {
    pub t: &'a PageText,
    pub r: &'a PageRule,
    pub print: &'a PagePrint,
    pub paper: &'a NodeStyle,
    pub x: f32,
    pub w: f32,
    pub d: f32,
    pub screen_h: f32,
    pub seed: u64,
    pub edit: &'a PageEdit,
    /// 正在画的这块有光标：它的正文按原文真排、画光标选区。
    pub field: Option<&'a Caret>,
    /// 正在画的这块的正文那段字（body 记下，paint 收走）。
    pub slot: Cell<Option<Text>>,
}

pub fn paint(out: &mut Vec<Prim>, theme: &Theme, doc: &Doc, s: &Sheet) -> Drawn {
    let d = s.dpr;
    let mut paper = doc.paper;
    if s.half {
        paper.shadow2 = theme.ui.page.half_shadow;
    }
    let g = &theme.global;
    let mut p = Painter { out, k: d, dpr: d, pencil: &theme.pencil, seed: doc.seed, opacity: 1.0, anchor: [s.rect[0], s.rect[1]], font: &g.font, font_mono: &g.font_mono, doodles: &theme.doodle, dry: false };
    sheet::paint(&mut p, s.rect, &paper, paper.fill, true);
    let radius = sheet::radius(&paper, d, s.rect);
    p.out.push(Prim::Clip { rect: s.rect, radius });
    p.opacity = s.alpha;

    let r = &theme.ui.page;
    let (left, w) = layout::column(r, s.settled[2] - s.settled[0], s.half, d);
    let mut col = Col { t: &theme.ui.page_text, r, print: &theme.ui.page_print, paper: &paper, x: s.rect[0] + left, w, d, screen_h: s.screen_h, seed: doc.seed, edit: &theme.ui.page_edit, field: None, slot: Cell::new(None) };
    let top = s.rect[1] - s.scroll;
    let vis = [s.rect[1].max(0.0), s.rect[3].min(s.screen_h)];
    let mut y = top + if s.half { r.half_top } else { r.top } * d;
    y += place(&mut p, vis, y, |p, y| head::paint(p, &col, doc, s.half, y));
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
    let red = shown.iter().position(|(b, _)| b.kind == Kind::Quote);
    let mut prev = None;
    let mut slots = Vec::new();
    for (i, &(b, src)) in shown.iter().enumerate() {
        y += blocks::gap(r, prev, &b.kind) * d;
        let photo = match src {
            Source::Doc(k) => doc.photos.get(&k),
            Source::Edit(_) => None,
        };
        col.field = s.edit.filter(|o| src == Source::Edit(o.at)).map(|o| &o.caret);
        let h = place(&mut p, vis, y, |p, y| blocks::paint(p, &col, b, y, red == Some(i), photo, i));
        if let Some(text) = col.slot.take() {
            slots.push(Slot { block: i, rows: [y, y + h], text });
        }
        y += h;
        prev = Some(&b.kind);
    }
    let mut links = Vec::new();
    y += place(&mut p, vis, y, |p, y| relations::paint(p, &col, &doc.relations, y, &mut links));
    p.out.push(Prim::Unclip);
    Drawn { height: y - top + r.bottom * d, links, slots }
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

/// 块的正文那段字（带加粗、斜体、双链下划线）：记进 c.slot。有光标的块按原文画（kb-text 真排，不预先折行），
/// 先铺选区、再字、再组字下划线和光标；高是 kb-text 排出来的。返回高度。
#[allow(clippy::too_many_arguments)]
pub(crate) fn body(p: &mut Painter, c: &Col, s: &str, spans: &[Span], ts: &TextStyle, x: f32, y: f32, w: f32) -> f32 {
    let Some(f) = c.field else {
        let start = p.out.len();
        let h = p.styled(s, spans, ts, x, y, w, Align::Start, f32::INFINITY);
        // 点字要知道这段怎么排：取刚出的那个文字图元（量的时候、空段落没出图元，就按同样的参数记一个原文的）。
        let text = p.out[start..].iter().rev().find_map(|i| if let Prim::Text(t) = i { Some(t.clone()) } else { None });
        c.slot.set(Some(text.unwrap_or_else(|| raw(p, s, spans, ts, x, y, w))));
        return h;
    };
    let k = p.k;
    let at = |r: Rect| [x + r[0] * k, y + r[1] * k, x + r[2] * k, y + r[3] * k];
    let e = c.edit;
    for r in &f.selection {
        fill(p, at(*r), 0.0, e.selection);
    }
    let t = raw(p, s, spans, ts, x, y, w);
    if !p.dry {
        p.out.push(Prim::Text(t.clone()));
    }
    for r in &f.compose {
        let r = at(*r);
        line(p, vec![[r[0], r[3]], [r[2], r[3]]], e.ink, e.compose * c.d);
    }
    let r = at(f.caret);
    fill(p, [r[0], r[1], r[0] + e.caret * c.d, r[3]], 0.0, e.ink);
    c.slot.set(Some(t));
    f.height * k
}

/// 不预先折行的文字图元：折行交给 kb-text（编辑中的字）。
#[allow(clippy::too_many_arguments)]
fn raw(p: &Painter, s: &str, spans: &[Span], ts: &TextStyle, x: f32, y: f32, w: f32) -> Text {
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
        spans: spans.to_vec(),
    }
}

/// 行内片段 → 纯文字 + 行内样式：加粗、斜体、双链的下划线（其余标记照普通字排）。
pub fn styled(runs: &[Run]) -> (String, Vec<Span>) {
    let mut s = String::new();
    let mut spans = Vec::new();
    for r in runs {
        let at = s.len();
        s.push_str(&r.text);
        let (bold, italic, underline) = (r.mark == Mark::Strong, r.mark == Mark::Emph, matches!(r.mark, Mark::Wiki(_)));
        if bold || italic || underline {
            spans.push(Span { range: at..s.len(), bold, italic, underline });
        }
    }
    (s, spans)
}

/// 页上的字不截断：一段多长排多长。返回高度。
pub(crate) fn text(p: &mut Painter, s: &str, ts: &TextStyle, x: f32, y: f32, w: f32) -> f32 {
    p.text(s, ts, x, y, w, Align::Start, f32::INFINITY)
}

/// 一行字的高（屏幕像素）。
pub(crate) fn line_h(ts: &TextStyle, d: f32) -> f32 {
    ts.size * ts.line_height * d
}

/// 颜色乘上整体透明度（纸上内容淡入）。
pub(crate) fn faded(c: Rgba, o: f32) -> Color {
    let [r, g, b, a] = c.0;
    [r, g, b, a * o]
}

pub(crate) fn fill(p: &mut Painter, rect: Rect, radius: f32, c: Rgba) {
    if !p.dry {
        p.out.push(Prim::Fill { rect, radius, color: faded(c, p.opacity) });
    }
}

/// 一圈几何线框（干净的纸边、方框，走 Pen::border 那一处）。
pub(crate) fn frame(p: &mut Painter, rect: Rect, c: Rgba, width: f32) {
    if !p.dry {
        Pen { pencil: p.pencil, color: faded(c, p.opacity), width, dpr: p.dpr, seed: p.seed }.border(p.out, rect, 0.0, p.k, false, [0.0, 0.0]);
    }
}

pub(crate) fn line(p: &mut Painter, points: Vec<Point>, c: Rgba, width: f32) {
    if !p.dry {
        p.out.push(Prim::Line { points, color: faded(c, p.opacity), width });
    }
}
