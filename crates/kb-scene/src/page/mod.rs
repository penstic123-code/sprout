//! 编辑页（design/editor.md「编辑页」）：一篇笔记（doc.rs）+ 纸的屏幕矩形 → 图元。只读；块模型是 kb-domain markdown.rs 的 `Block` 列表，不再解析。
//! 版面引擎不知道页在屏幕哪儿：给它纸此刻的矩形和停下来的矩形（版心宽按后者算，长成整页的过渡里字不重排），它排版、画、报内容多高和关系名字的位置。
//! 纸放哪由 layout.rs `paper` 一处决定；纸本身是卡片那份纸（sheet.rs）。从上往下：路径、标题、元信息、短粗墨线（head.rs）→ 正文块（blocks.rs，照片在 photo.rs）→ 关系（relations.rs）。
//! 红只有一处：页里第一个引文的大引号（`red_quote`），其余引号、待办的勾都是墨。

pub mod blocks;
pub mod doc;
pub mod head;
pub mod layout;
pub mod photo;
pub mod relations;

use kb_domain::{Id, markdown::{Block, Kind}};
use kb_theme::{NodeStyle, PagePrint, PageRule, PageText, Rgba, TextStyle, Theme};

use crate::{
    draw::{Align, Color, Point, Prim, Rect},
    painter::Painter,
    pencil::Pen,
    sheet,
};

pub use doc::Doc;

/// 这一帧的纸。屏幕物理像素。
pub struct Sheet {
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
}

pub struct Drawn {
    /// 内容从纸顶算起多高（含上下留白）：滚动的上限按它。
    pub height: f32,
    /// 关系里每个名字的屏幕矩形和它的笔记（点了打开那张卡）。
    pub links: Vec<(Rect, Id)>,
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
}

/// 红给哪个块：页里第一个引文（它的大引号）；没有引文就没有红。整页只在这里判断一次。
pub fn red_quote(blocks: &[Block]) -> Option<usize> {
    blocks.iter().position(|b| b.kind == Kind::Quote)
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
    let col = Col { t: &theme.ui.page_text, r, print: &theme.ui.page_print, paper: &paper, x: s.rect[0] + left, w, d, screen_h: s.screen_h, seed: doc.seed };
    let top = s.rect[1] - s.scroll;
    let vis = [s.rect[1].max(0.0), s.rect[3].min(s.screen_h)];
    let mut y = top + if s.half { r.half_top } else { r.top } * d;
    y += place(&mut p, vis, y, |p, y| head::paint(p, &col, doc, s.half, y));
    let red = red_quote(&doc.blocks);
    let mut prev = None;
    for (i, b) in doc.blocks.iter().enumerate() {
        y += blocks::gap(r, prev, &b.kind) * d;
        y += place(&mut p, vis, y, |p, y| blocks::paint(p, &col, b, y, red == Some(i), doc.photos.get(&i), i));
        prev = Some(&b.kind);
    }
    let mut links = Vec::new();
    y += place(&mut p, vis, y, |p, y| relations::paint(p, &col, &doc.relations, y, &mut links));
    p.out.push(Prim::Unclip);
    Drawn { height: y - top + r.bottom * d, links }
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
