//! 阅读页怎么响应：点击事件、Esc 之外的落点判断、搜索翻页、橡皮擦命中。

use std::collections::HashSet;

use kb_domain::{
    Id, Snapshot,
    page_anchor::At,
};
use kb_reader::OutlineItem;
use kb_ui::{Event, geom::contains};

use super::*;

impl Reading {
    /// p 落在书页上面叠着的东西里（动作条、底栏、二级面板、目录、搜索栏、文字标注框）：不算点书页。
    pub(super) fn on_overlay(&self, p: [f32; 2]) -> bool {
        self.bar_rect.is_some_and(|b| contains(b, p))
            || self.dock_rect.is_some_and(|dk| contains(dk, p))
            || self.style_pop_rect.is_some_and(|sp| contains(sp, p))
            || (self.toc_open && self.toc_rect.is_some_and(|rc| contains(rc, p)))
            || (self.search.open && self.search.panel_rect.is_some_and(|rc| contains(rc, p)))
            || self.text_draft.as_ref().is_some_and(|td| contains(td.rect, p))
    }

    pub(super) fn step_search(&mut self, delta: isize) {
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
        let mut out = Handled { back: false, excerpt: None, pick: None, crop: None, open_board: false, focus_card: self.clicked_mark.take() };
        for e in events {
            let Event::Clicked(i) = *e else { continue };
            if i == id("back") {
                out.back = true;
            } else if i == id("board_open") {
                out.open_board = true;
            } else if i == id("pick") {
                self.pick = !self.pick;
                out.pick = Some(self.pick);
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

/// 点 p 到线段 ab 的最短距离（PDF 点）。
pub(super) fn point_to_seg(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 1e-6 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - (a[0] + dx * t)).hypot(p[1] - (a[1] + dy * t))
}

/// 橡皮擦：收集该页上任意线段距离点击/拖动位置 `radius`（PDF 点）以内的持久化手绘、荧光笔或文字标注 id。
pub(super) fn hit_pdf_strokes(snap: &Snapshot, book: Id, page: u32, at: [f32; 2], radius: f32, hit: &mut HashSet<Id>) {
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
