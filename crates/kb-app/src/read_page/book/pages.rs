//! 书页怎么画：纸、摘录标注、已存笔迹（手绘 / 荧光笔 / T 文字标注）、搜索命中、拖选预览。
//! 已存笔迹按页建一份索引（快照没换版不重建），每帧只画看得见的页上的那几笔。

use std::collections::HashMap;

use kb_domain::{
    Id, Snapshot,
    page_anchor::At,
};
use kb_reader::Tile;
use kb_scene::{
    draw::{Align, Prim, Rect},
    measure,
};
use kb_theme::{Rgba, TextStyle, Theme};
use kb_ui::Ui;

use super::*;
use crate::{
    overlays::PageIn,
    read_page::epub_lay::{EpubDraw, EpubPage, LineStyle},
};

/// 一笔笔迹每帧都要的样式，进页之前查好一次（不在每笔里重查主题）。
struct Look<'a> {
    theme: &'a Theme,
    d: f32,
    hl: Rgba,
    pen: Rgba,
    /// 文字标注：纸面字样、底框填充、底框圆角。
    body: &'a TextStyle,
    paper_fill: Rgba,
    tip_radius: f32,
}

/// 一笔：屏幕点（页坐标已转好）、画在哪种笔、色名（None = 用该笔当前色）、粗细倍数、文字标注。
struct Ink<'a> {
    pts: Vec<[f32; 2]>,
    highlighter: bool,
    color: Option<&'a str>,
    size: f32,
    label: Option<&'a str>,
}

impl Look<'_> {
    /// scale：屏幕像素 / 页面点。
    fn prims(&self, items: &mut Vec<Prim>, ink: Ink, scale: f32) {
        let (theme, d) = (self.theme, self.d);
        let r = &theme.ui.read;
        let fallback = if ink.highlighter { self.hl } else { self.pen };
        let base = ink.color.map_or(fallback, |c| palette_rgba(theme, c, fallback));
        if let Some(txt) = ink.label.filter(|t| !t.is_empty())
            && let Some(&origin) = ink.pts.first()
        {
            let [size, lo, hi, pad_w, min_w, line, inset] = r.ink_text;
            let font = (size * scale).clamp(lo * d, hi * d);
            let w = (measure::width(txt, font / d, self.body.tracking) * d + pad_w * d).max(min_w * d);
            let lh = font * line;
            let rc = [origin[0], origin[1] - lh / 2.0, origin[0] + w, origin[1] + lh / 2.0];
            let [fill_a, edge_a, edge_w] = r.ink_box;
            items.push(Prim::Fill { rect: rc, radius: self.tip_radius, corner: 1.0, color: self.paper_fill.alpha(fill_a) });
            items.push(Prim::Line { points: vec![[rc[0], rc[1]], [rc[2], rc[1]], [rc[2], rc[3]], [rc[0], rc[3]], [rc[0], rc[1]]], color: base.alpha(edge_a), width: edge_w * d });
            let ts = TextStyle { size: font / d, color: base, max_lines: 1.0, ..*self.body };
            crate::paint::text(items, theme, [rc[0] + inset * d, rc[1] + (lh - font) / 2.0], w, txt, &ts, d, Align::Start);
            return;
        }
        if ink.pts.len() < 2 {
            return;
        }
        let (color, width) = if ink.highlighter {
            (base.alpha(r.hl_alpha[0]), (r.hl_width[0] * scale * ink.size).max(r.hl_width[1] * d))
        } else {
            (base.0, (r.pen_width[0] * scale * ink.size).max(r.pen_width[1] * d))
        };
        items.push(Prim::Line { points: ink.pts, color, width });
    }
}

/// 这本书每页上的已存笔迹 id（BTreeMap 按 id 排，所以按落笔先后画）。
fn index(snap: &Snapshot, book: Id) -> HashMap<u32, Vec<Id>> {
    let mut by_page: HashMap<u32, Vec<Id>> = HashMap::new();
    for st in snap.strokes.values() {
        if let Some(p) = st.page.as_ref().filter(|p| p.note == book)
            && let At::Pdf { page } = p.at
        {
            by_page.entry(page).or_default().push(st.id);
        }
    }
    by_page
}

impl Reading {
    /// 画书区：桌面底、每页纸 + 上面的标注和笔迹，裁在书区里。flash：回跳那张卡和它的扫过进度。
    pub(super) fn draw_pages(
        &mut self,
        ui: &mut Ui,
        f: &PageIn,
        lay: &Lay,
        marks: &[Mark],
        flash: Option<(Id, f32)>,
        epub_pages: Option<&[EpubPage]>,
    ) {
        let (r, d, theme) = (&f.theme.ui.read, f.dpr, f.theme);
        if self.ink.as_ref().is_none_or(|(rev, _)| *rev != f.snap.rev) {
            self.ink = Some((f.snap.rev, index(f.snap, self.book.id)));
        }
        let by_page = &self.ink.as_ref().expect("刚建过索引").1;
        let paper = theme.ui_style("page_paper", &[]);
        let body = if paper.body.opacity > 0.0 { &paper.body } else { &theme.ui.page_text.body };
        let look = Look {
            theme,
            d,
            hl: palette_rgba(theme, &self.hl_color, r.mark),
            pen: palette_rgba(theme, &self.pen_color, r.mark),
            body,
            paper_fill: paper.fill,
            tip_radius: theme.ui_style("read_tip", &[]).radius * d,
        };
        let mark_radius = theme.ui_style("read_mark", &[]).radius * d;
        let sel_rgba = palette_rgba(theme, &self.excerpt_color, r.mark);
        let hit_rgba = palette_rgba(theme, "coral", r.mark);
        let hidden = |id: &Id| self.erasing.contains(id) || self.pending_erase.iter().any(|(_, set)| set.contains(id));

        self.mark_hits.clear();
        let area = lay.area;
        ui.prims([Prim::Fill { rect: area, radius: 0.0, corner: 1.0, color: theme.global.background.0 }, Prim::Clip { rect: area, radius: 0.0, corner: 1.0 }]);
        let src_id = self.book.id.to_string();
        for &k in &lay.visible {
            let (rc, size) = (lay.shown[k as usize], lay.sizes[k as usize]);
            let scale = (rc[2] - rc[0]) / size[0].max(1.0);
            ui.surface(id("paper").child(k as usize), rc, "page_paper");
            ui.prims([Prim::Clip { rect: rc, radius: paper.radius * d, corner: paper.corner }]);
            if let Some(ep) = epub_pages.and_then(|ps| ps.get(k as usize)) {
                let mut page_items = Vec::new();
                draw_epub_page(&mut page_items, theme, rc, size, scale, mark_radius, k, lay.sizes.len(), ep);
                ui.prims(page_items);
            } else {
                ui.prims([Prim::Image { rect: rc, src: crate::books::page_src(&src_id, k, Tile::WHOLE), alpha: 1.0 }]);
            }
            ui.prims([Prim::Unclip]);
            let mut items = Vec::new();
            // MarginNote 风格彩色原文框 / 高亮条
            for m in marks.iter().filter(|m| m.page == k) {
                let screen: Vec<Rect> = m.rects.iter().map(|x| rect_on(rc, size, *x)).collect();
                self.mark_hits.extend(screen.iter().map(|&sr| (sr, m.node)));
                let p = flash.filter(|(n, _)| *n == m.node).map_or(1.0, |(_, p)| p);
                let col = palette_rgba(theme, m.color.as_deref().unwrap_or("sun"), r.mark);
                if m.framed {
                    screen.iter().for_each(|s| color_box(&mut items, theme, col, *s, p, d));
                } else {
                    color_highlight(&mut items, theme, col, &screen, p, d);
                }
            }
            // 书内搜索命中高亮
            if self.search.open {
                for (hi, h) in self.search.hits.iter().enumerate().filter(|(_, h)| h.page == k) {
                    let alpha = r.hit_alpha[usize::from(hi != self.search.index)];
                    items.extend(h.rects.iter().map(|x| Prim::Fill { rect: rect_on(rc, size, *x), radius: mark_radius, corner: 1.0, color: hit_rgba.alpha(alpha) }));
                }
            }
            // 已存笔迹、刚画完还没回来的、正在画的
            for st in by_page.get(&k).into_iter().flatten().filter(|id| !hidden(id)).filter_map(|id| f.snap.strokes.get(id)) {
                let pts = st.points.iter().map(|pt| to_screen(rc, size, [pt[0] as f32, pt[1] as f32])).collect();
                look.prims(&mut items, Ink { pts, highlighter: st.tool == "highlighter", color: st.color.as_deref(), size: st.size.unwrap_or(1.0), label: st.label.as_deref() }, scale);
            }
            for st in self.pending_draw.iter().map(|(_, s)| s).chain(self.live_stroke.as_ref()).filter(|s| s.page == k) {
                let pts = st.points.iter().map(|pt| to_screen(rc, size, *pt)).collect();
                look.prims(&mut items, Ink { pts, highlighter: st.highlighter, color: Some(st.color.as_str()), size: st.size, label: st.label.as_deref() }, scale);
            }
            // 当前选区预览（带所选 MarginNote 颜色）
            if let Some(s) = self.sel.as_ref().filter(|s| s.page == k) {
                for x in &s.rects {
                    let sr = rect_on(rc, size, *x);
                    if s.cropped {
                        color_box(&mut items, theme, sel_rgba, sr, 1.0, d);
                    } else {
                        items.push(Prim::Fill { rect: sr, radius: mark_radius, corner: 1.0, color: sel_rgba.alpha(r.sel_alpha) });
                    }
                }
            }
            ui.prims(items);
        }
        ui.prims([Prim::Unclip]);
    }
}

/// 纯矢量绘制一页 EPUB：代码块底色、引文竖条、排好行字与底部页码。
#[allow(clippy::too_many_arguments)]
fn draw_epub_page(
    items: &mut Vec<Prim>,
    theme: &Theme,
    rc: Rect,
    size: [f32; 2],
    scale: f32,
    mark_radius: f32,
    page_idx: u32,
    total_pages: usize,
    ep: &EpubPage,
) {
    let r = &theme.ui.read;
    let pt = &theme.ui.page_text;
    let code_fill = pt.body.color.alpha(r.epub_bar[2]);
    let bar_col = pt.small.color.alpha(r.epub_footer[2]);
    for draw in &ep.draws {
        match draw {
            EpubDraw::CodeBox(rect) => {
                items.push(Prim::Fill { rect: rect_on(rc, size, *rect), radius: mark_radius, corner: 1.0, color: code_fill });
            }
            EpubDraw::QuoteBar(rect) => {
                items.push(Prim::Fill { rect: rect_on(rc, size, *rect), radius: mark_radius, corner: 1.0, color: bar_col });
            }
            EpubDraw::Line(line) => {
                let base = match line.style {
                    LineStyle::Heading(_) => pt.heading,
                    LineStyle::Body | LineStyle::ListItem => pt.body,
                    LineStyle::Quote => pt.quote,
                    LineStyle::Code => pt.code,
                };
                let ts = TextStyle { size: line.size, line_height: line.line_height, max_lines: 1.0, ..base };
                let origin = to_screen(rc, size, [line.x, line.top_y]);
                let max_w = (rc[2] - origin[0]).max(line.max_w * scale);
                crate::paint::text(items, theme, origin, max_w, &line.text, &ts, scale, Align::Start);
            }
        }
    }
    let [f_size, f_bottom, f_alpha] = r.epub_footer;
    let f_ts = TextStyle { size: f_size, opacity: f_alpha, max_lines: 1.0, ..pt.small };
    let f_label = format!("{} / {}", page_idx + 1, total_pages);
    let f_top = f_bottom + f_size * f_ts.line_height;
    let f_origin = to_screen(rc, size, [r.epub_inset[0], f_top]);
    let f_w = (size[0] - 2.0 * r.epub_inset[0]).max(1.0) * scale;
    crate::paint::text(items, theme, f_origin, f_w, &f_label, &f_ts, scale, Align::Center);
}
