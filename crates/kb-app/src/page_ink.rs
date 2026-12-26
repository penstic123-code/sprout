//! 在编辑页上画（design/editor.md「在页上画」）：画笔、橡皮擦的手势，抬笔时定挂点（字上 / 页边 / 页顶，kb_domain::page_anchor），
//! 发一条带 `page` 的 draw（和白板同一个命令、同一份撤销）；每帧把挂点按块的排版换成屏幕位置交给 kb-scene page/ink.rs 画。
//! 挂点怎么认块、改正文时怎么搬，规则全在 kb_domain::page_anchor（搬挂点在 patch 里做，和写回同一次操作）；这里只做"块 → 屏幕"。
//! 点存的是相对挂点的页面单位（逻辑像素）；拖动中的一笔相对版心左边、内容顶（跟着页滚）。

use std::{collections::HashMap, sync::Arc};

use kb_domain::{Id, Snapshot, Stroke, fnv64, page_anchor::{self, At, PageAnchor}};
use kb_render::text::{spans, style};
use kb_scene::{
    draw::{Prim, Rect},
    ink::{fit, snap as assist},
    page::{Doc, InkFrame, Overlay, Slot, ink::{self, Placed}},
    ui::{InkTool, Sketch},
};
use kb_text::{Field, Typesetter};
use kb_theme::Theme;
use kb_ui::Input;
use serde_json::json;

use crate::{ops::Request, sketch::Sketcher};

/// 这一帧页在哪：版心左边和宽、标题顶（已减去滚动）、一个页面单位多少屏幕像素（kb-scene page/mod.rs `ink_frame`，聚焦看和编辑页换算成同一套）；块的排版（slots 正文、photos 照片，都是盖上编辑之后的顺序）。
pub struct Frame<'a> {
    pub doc: &'a Arc<Doc>,
    pub edit: Option<&'a Overlay>,
    pub slots: &'a [Slot],
    pub photos: &'a [(usize, [f32; 2])],
    pub col: [f32; 2],
    pub top: f32,
    pub d: f32,
}

impl<'a> Frame<'a> {
    pub fn new(doc: &'a Arc<Doc>, edit: Option<&'a Overlay>, slots: &'a [Slot], photos: &'a [(usize, [f32; 2])], at: InkFrame) -> Self {
        Self { doc, edit, slots, photos, col: [at.origin[0], at.col_w], top: at.origin[1], d: at.unit }
    }
}

impl Frame<'_> {
    /// 页面单位的点（相对版心左边、内容顶）→ 屏幕。
    fn screen(&self, p: [f32; 2]) -> [f32; 2] {
        [self.col[0] + p[0] * self.d, self.top + p[1] * self.d]
    }

    fn page(&self, p: [f32; 2]) -> [f32; 2] {
        [(p[0] - self.col[0]) / self.d, (p[1] - self.top) / self.d]
    }

    /// 页上第 i 块（盖上编辑之后的顺序）从上到下占的屏幕 y。
    fn rows(&self, i: usize) -> Option<[f32; 2]> {
        self.slots.iter().map(|s| (s.block, s.rows)).chain(self.photos.iter().copied()).find(|(b, _)| *b == i).map(|(_, r)| r)
    }
}

#[derive(Default)]
pub struct PageInk {
    /// 这篇笔记页上的笔迹：按（笔记，快照版本）取一次。
    strokes: Vec<Stroke>,
    of: Option<(Id, u64)>,
    /// doc 每块的纯文字（认块用），按 doc 取一次。
    texts: Vec<String>,
    texts_of: Option<Arc<Doc>>,
    /// 字上的挂点在那段字里的排版位置：按（这段字、字号、折行宽、第几个字）记住，不每帧排。
    carets: HashMap<(u64, u32, u32, u32), [f32; 2]>,
    /// 正在画的一笔（点相对版心左边、内容顶，页面单位）、橡皮擦这一下擦到的。
    live: Option<Sketch>,
    /// 上一帧每条笔迹的屏幕点：橡皮擦按它找。
    drawn: Vec<(Id, Vec<[f32; 2]>)>,
}

impl PageInk {
    /// 换了笔记、快照或 doc：重取这页的笔迹和每块的文字。
    fn sync(&mut self, snap: &Snapshot, doc: &Arc<Doc>) {
        if self.of != Some((doc.node, snap.rev)) {
            if self.of.is_none_or(|(n, _)| n != doc.node) {
                self.carets.clear();
            }
            self.of = Some((doc.node, snap.rev));
            self.strokes = snap.strokes.values().filter(|s| s.page.as_ref().is_some_and(|p| p.note == doc.node && !matches!(p.at, At::Pdf { .. }))).cloned().collect();
        }
        if !self.texts_of.as_ref().is_some_and(|d| Arc::ptr_eq(d, doc)) {
            self.texts = page_anchor::texts(&doc.blocks);
            self.texts_of = Some(doc.clone());
        }
    }

    /// 正在画（或擦）：页上的点字这时不接。
    pub fn busy(&self) -> bool {
        self.live.is_some()
    }

    /// 失焦、关闭、切换工具或撕离浮窗时丢掉尚未落盘的一笔，避免残留半截笔迹。
    pub fn cancel(&mut self) {
        self.live = None;
    }

    /// 页上的指针：at 是落在纸上能画的地方（调用方已去掉画笔条、小纸）。按下起笔，按着跟，松手定挂点、发 draw / erase。
    #[allow(clippy::too_many_arguments)]
    pub fn pointer(&mut self, tool: InkTool, input: &Input, at: Option<[f32; 2]>, sk: &Sketcher, theme: &Theme, snap: &Snapshot, f: &Frame, ts: &mut Typesetter) -> Option<Request> {
        self.sync(snap, f.doc);
        if input.pressed && at.is_some() {
            let pen = |v: f32| Some(v).filter(|v| (*v - 1.0).abs() > 1e-3 && tool == InkTool::Brush);
            let (size, alpha) = (pen(sk.pen.size(&sk.brush, theme)), pen(sk.pen.alpha(&sk.brush, theme)));
            self.live = Some(Sketch { tool, brush: sk.brush.clone(), color: sk.color.clone(), size, alpha, points: Vec::new(), erasing: Default::default() });
        }
        let eraser = sk.pen.eraser(theme) * f.d;
        let sk_live = self.live.as_mut()?;
        if let Some(p) = input.pointer.filter(|_| input.down || input.released) {
            if sk_live.tool == InkTool::Eraser {
                let near = |pts: &Vec<[f32; 2]>| pts.iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) <= eraser);
                sk_live.erasing.extend(self.drawn.iter().filter(|(_, pts)| near(pts)).map(|(id, _)| *id));
            } else {
                let q = f.page(p);
                fit::push(&mut sk_live.points, [q[0] as f64, q[1] as f64, 1.0], theme.stroke.sample as f64);
            }
        }
        if !input.released {
            return None;
        }
        let sk_live = self.live.take()?;
        match sk_live.tool {
            InkTool::Eraser if !sk_live.erasing.is_empty() => Some(Request::Erase(sk_live.erasing.into_iter().collect())),
            InkTool::Brush if sk_live.points.len() > 1 => {
                let st = &theme.stroke;
                let mut points = fit::finish(&sk_live.points, st.smooth as usize, st.tolerance as f64);
                let mut arrow = false;
                if let Some(s) = assist::snap(&points, st.snap as f64, st.close as f64) {
                    (points, arrow) = (s.points, s.arrow);
                }
                // 挂点按笔迹外接框的中心定；点换成相对挂点。
                let (lo, hi) = points.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
                let mid = f.screen([((lo[0] + hi[0]) / 2.0) as f32, ((lo[1] + hi[1]) / 2.0) as f32]);
                let (at, origin) = self.anchor(mid, f, ts);
                let home = f.page(origin);
                for p in &mut points {
                    (p[0], p[1]) = (p[0] - home[0] as f64, p[1] - home[1] as f64);
                }
                let page = PageAnchor { note: f.doc.node, at, home };
                let mut args = json!({ "brush": sk_live.brush, "color": sk_live.color, "size": sk_live.size, "alpha": sk_live.alpha, "points": points, "arrow": arrow, "page": page });
                if let Some(m) = args.as_object_mut() {
                    // 没有的项不带（命令的 schema 不收 null）。
                    m.retain(|_, v| !v.is_null());
                }
                Some(Request::Draw(args))
            }
            _ => None,
        }
    }

    /// 笔迹中心 mid（屏幕）落在哪：版心里的一段字上 → 挂最近的字；在第一块上面（或页上没有块）→ 页顶；
    /// 别处 → 挂在页边（左半边挂左、右半边挂右），挂哪一块见 `host_block`。返回挂点和它此刻的屏幕位置。抬笔前已收掉打字，页上的块就是 doc 的块。
    fn anchor(&mut self, mid: [f32; 2], f: &Frame, ts: &mut Typesetter) -> (At, [f32; 2]) {
        let (left, right) = (f.col[0], f.col[0] + f.col[1]);
        let on_text = (left..=right).contains(&mid[0]).then(|| f.slots.iter().find(|s| (s.rows[0]..=s.rows[1]).contains(&mid[1]))).flatten();
        if let Some(slot) = on_text.filter(|s| s.block < self.texts.len()) {
            let t = &slot.text;
            let sp = spans(t);
            let mut field = Field::new(ts, &style(t, &sp), 0);
            field.point((mid[0] - t.origin[0]) / t.scale, (mid[1] - t.origin[1]) / t.scale, false);
            let char = t.text[..field.focus()].chars().count() as u32;
            let c = field.caret(0.0);
            let key = page_anchor::key(&self.texts, slot.block);
            return (At::Text { key, char }, [t.origin[0] + c[0] * t.scale, t.origin[1] + c[1] * t.scale]);
        }
        let rows: Vec<(usize, [f32; 2])> = (0..self.texts.len()).filter_map(|i| f.rows(i).map(|r| (i, r))).collect();
        match host_block(&rows, mid[1]) {
            None => (At::Top, [left, f.top]),
            Some((i, r)) => {
                let side = mid[0] > (left + right) / 2.0;
                (At::Margin { key: page_anchor::key(&self.texts, i), right: side }, [if side { right } else { left }, r[0]])
            }
        }
    }

    /// 画这页的笔迹和正在画的一笔（纸和正文画完之后）。paper：纸此刻的矩形；alpha：纸上内容的透明度。
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&mut self, out: &mut Vec<Prim>, theme: &Theme, snap: &Snapshot, f: &Frame, ts: &mut Typesetter, paper: Rect, alpha: f32, win: [f32; 2]) {
        self.sync(snap, f.doc);
        let orphan = theme.ui_style("page_ink_orphan", &[]).opacity;
        let erased = theme.stroke.eraser.color.0[3];
        let strokes = std::mem::take(&mut self.strokes);
        let mut placed = Vec::with_capacity(strokes.len());
        self.drawn.clear();
        for s in &strokes {
            let a = s.page.as_ref().expect("只收了带 page 的笔迹");
            let (origin, found) = self.origin(a, f, ts);
            let erasing = self.live.as_ref().is_some_and(|l| l.erasing.contains(&s.id));
            let fade = if found { 1.0 } else { orphan } * if erasing { erased } else { 1.0 };
            self.drawn.push((s.id, s.points.iter().map(|p| [origin[0] + p[0] as f32 * f.d, origin[1] + p[1] as f32 * f.d]).collect()));
            placed.push(Placed { stroke: s, origin, fade });
        }
        let live = self.live.as_ref().filter(|l| l.tool == InkTool::Brush).map(|l| (l, f.screen([0.0, 0.0])));
        ink::paint(out, theme, paper, alpha, &placed, live, f.d, win);
        drop(placed);
        self.strokes = strokes;
    }

    /// 挂点此刻的屏幕位置，和块找没找到（找不到的留在 home、画淡）。块找到了但这一帧没排出来（没有正文的块挂字）也留在 home，不淡。
    fn origin(&mut self, a: &PageAnchor, f: &Frame, ts: &mut Typesetter) -> ([f32; 2], bool) {
        let home = f.screen(a.home);
        let Some(key) = a.at.key() else { return (home, true) };
        let Some(i) = page_anchor::find(&self.texts, key) else { return (home, false) };
        let i = shown(i, f.edit);
        let at = match &a.at {
            At::Text { char, .. } => {
                // 正在编辑的那块，排出来的字里夹着露出的 Markdown 符号（淡的）：挂点的字序不数它们，笔迹才不会随打字横移。
                let faint = f.edit.filter(|o| o.at.is_some_and(|k| o.first + k == i)).map_or(&[][..], |o| &o.caret.faint[..]);
                f.slots.iter().find(|s| s.block == i).map(|s| self.caret(ts, s, *char, faint))
            }
            At::Margin { right, .. } => f.rows(i).map(|r| [if *right { f.col[0] + f.col[1] } else { f.col[0] }, r[0]]),
            At::Top | At::Pdf { .. } => None,
        };
        (at.unwrap_or(home), true)
    }

    /// 这段字里第 char 个字（不数 faint 里的符号）的左上角（屏幕）。
    fn caret(&mut self, ts: &mut Typesetter, slot: &Slot, char: u32, faint: &[std::ops::Range<usize>]) -> [f32; 2] {
        let t = &slot.text;
        let off = *self.carets.entry((fnv64(&t.text), t.size.to_bits(), t.max_width.to_bits(), char)).or_insert_with(|| {
            let at = t.text.char_indices().filter(|(b, _)| !faint.iter().any(|r| r.contains(b))).nth(char as usize).map_or(t.text.len(), |(b, _)| b);
            let sp = spans(t);
            let c = Field::new(ts, &style(t, &sp), at).caret(0.0);
            [c[0], c[1]]
        });
        [t.origin[0] + off[0] * t.scale, t.origin[1] + off[1] * t.scale]
    }
}

/// 页边的笔迹挂哪一块（rows：每块的屏幕 y 范围）：竖直范围包着落点的那块（空行块也算）——笔迹存的是相对块顶的偏移，
/// 块长高、挪位置它跟着走，画在空行里的就一直在空行里；没有块包着就挂落点下面最近的一块（偏移为负），下面没有就挂最后一块；
/// 落点在所有块上面（标题那一带）是 None，挂页顶。
fn host_block(rows: &[(usize, [f32; 2])], y: f32) -> Option<(usize, [f32; 2])> {
    let top = |a: &&(usize, [f32; 2]), b: &&(usize, [f32; 2])| a.1[0].total_cmp(&b.1[0]);
    let first = rows.iter().min_by(top)?;
    if y < first.1[0] {
        return None;
    }
    let found = rows.iter().find(|(_, r)| r[0] <= y && y <= r[1]).or_else(|| rows.iter().filter(|(_, r)| r[0] > y).min_by(top)).or_else(|| rows.iter().max_by(top));
    found.copied()
}

/// doc 的第 i 块在盖上编辑之后是页上第几块：编辑盖住的那几块落在编辑里同一位置（多出来的落在最后一块），后面的跟着挪。
fn shown(i: usize, edit: Option<&Overlay>) -> usize {
    match edit {
        Some(o) if i >= o.first + o.count => i - o.count + o.blocks.len(),
        Some(o) if i >= o.first => o.first + (i - o.first).min(o.blocks.len().saturating_sub(1)),
        _ => i,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 笔迹落在哪一块：包着落点的块（空行块也算）；块之间的缝挂下面那块（偏移为负）；最后一块下面挂最后一块；所有块上面是页顶。
    #[test]
    fn host_block_picks_the_block_that_contains_the_point() {
        // 甲 [10,30]；空行块 [40,100]；乙 [110,130]
        let rows = [(0, [10.0, 30.0]), (1, [40.0, 100.0]), (2, [110.0, 130.0])];
        assert_eq!(host_block(&rows, 70.0).map(|x| x.0), Some(1));
        assert_eq!(host_block(&rows, 35.0).map(|x| x.0), Some(1), "缝里挂下面的块");
        assert_eq!(host_block(&rows, 500.0).map(|x| x.0), Some(2), "最后一块下面挂最后一块");
        assert_eq!(host_block(&rows, 5.0), None);
        // 上面的块长高两行（每行 20）：空行块往下挪，同一个偏移的笔迹跟着走，仍在空行块里。
        let grown = [(0, [10.0, 70.0]), (1, [80.0, 140.0]), (2, [150.0, 170.0])];
        let off = 70.0 - rows[1].1[0];
        let y = grown[1].1[0] + off;
        assert_eq!(host_block(&grown, y).map(|x| x.0), Some(1));
        assert!(y > 70.0, "笔迹往下挪了");
    }
}
