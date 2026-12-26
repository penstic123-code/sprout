//! 书页上的指针：按下起笔 / 起拖 / 开 T 标注框，拖动里长笔迹、擦、框选、拖选字，松手收笔、擦、点摘录框，回车或选中即摘就摘。
//! 按在工具栏、面板、动作条、目录、搜索栏、顶栏上不算点书页。

use std::collections::{HashMap, HashSet};

use kb_domain::{
    Id,
    page_anchor::{At, PageAnchor},
};
use kb_reader::TextLayer;
use kb_ui::{Key, geom::contains};
use serde_json::json;

use super::{*, input::hit_pdf_strokes};
use crate::{ops::Request, overlays::PageIn, read_page::epub_lay::EpubLayout};

/// 这一帧指针做完的事：框选截图任务、是不是选中即摘摘的。
pub(super) struct Touched {
    pub crop: Option<CropJob>,
    pub picked: bool,
}

impl Reading {
    /// over：指针在书区且这一层最上（没在拖分屏缝）时的位置。持久化请求推进 requests。
    pub(super) fn touch(&mut self, f: &PageIn, lay: &Lay, layers: &HashMap<u32, TextLayer>, epub: Option<&EpubLayout>, over: Option<[f32; 2]>, requests: &mut Vec<Request>) -> Touched {
        let (r, d) = (&f.theme.ui.read, f.dpr);
        let (shown, sizes) = (&lay.shown, lay.sizes);

        if self.carry_selection(f, lay, over) {
            return Touched { crop: None, picked: false };
        }

        if f.input.pressed
            && let Some(p) = over
            && p[1] > lay.top_bar_h
            && !self.on_overlay(p)
        {
            // 点到二级面板外自动收起样式面板
            self.style_pop = None;
            // 若正在输入文字标注，点到别处先提交已有文字
            if let Some(td) = self.text_draft.take() {
                self.commit_text_draft(td, f.snap.rev, requests);
            }
            self.sel = None;
            self.live_stroke = None;
            self.erasing.clear();
            if let Some(k) = lay.page_at(p) {
                let from = to_page(shown[k as usize], sizes[k as usize], p);
                let drag = |tool| Drag { page: k, from, start: p, tool };
                match self.tool {
                    ReadTool::Highlighter if !self.is_epub => {
                        self.live_stroke = Some(InkStroke { page: k, highlighter: true, color: self.hl_color.clone(), size: WIDTHS[self.hl_width].1, label: None, points: vec![from] });
                        self.drag = Some(drag(ReadTool::Highlighter));
                    }
                    ReadTool::Pen if !self.is_epub => {
                        self.live_stroke = Some(InkStroke { page: k, highlighter: false, color: self.pen_color.clone(), size: WIDTHS[self.pen_width].1, label: None, points: vec![from] });
                        self.drag = Some(drag(ReadTool::Pen));
                    }
                    ReadTool::Eraser if !self.is_epub => {
                        hit_pdf_strokes(f.snap, self.book.id, k, from, r.eraser_pt, &mut self.erasing);
                        self.drag = Some(drag(ReadTool::Eraser));
                    }
                    ReadTool::Crop if !self.is_epub => self.drag = Some(drag(ReadTool::Crop)),
                    ReadTool::TextNote if !self.is_epub => {
                        // T 文字标注：点击书页任意位置立即打开文字批注输入框。
                        let [bw, bh] = r.note_box.map(|v| v * d);
                        let [mx, my] = r.float_gap.map(|v| v * d);
                        let area = lay.area;
                        let bx = p[0].clamp(area[0] + mx, (area[2] - bw - mx).max(area[0] + mx));
                        let by = (p[1] - bh / 2.0).clamp(lay.top_bar_h + my, (f.win[1] - bh - my).max(lay.top_bar_h + my));
                        self.text_draft = Some(TextDraft { page: k, at: from, text: String::new(), fresh: true, ending: false, rect: [bx, by, bx + bw, by + bh] });
                    }
                    // 默认态（EPUB 下仅保留选字与点原文标注回跳）：点在已有原文彩色摘录框上（且不拖动），松手时定位白板对应卡片；拖动则直接选字。
                    ReadTool::Select | ReadTool::Highlighter | ReadTool::Pen | ReadTool::Eraser | ReadTool::Crop | ReadTool::TextNote => {
                        self.drag = Some(drag(ReadTool::Select));
                    }
                }
            }
        }

        if let (Some(g), Some(p)) = (&self.drag, f.input.pointer.filter(|_| f.input.down)) {
            let k = g.page as usize;
            if k < shown.len() {
                let to = to_page(shown[k], sizes[k], p);
                let far = (p[0] - g.start[0]).hypot(p[1] - g.start[1]) > r.drag * d;
                match g.tool {
                    ReadTool::Highlighter | ReadTool::Pen => {
                        if let Some(st) = self.live_stroke.as_mut()
                            && st.points.last().is_none_or(|last| (last[0] - to[0]).hypot(last[1] - to[1]) > r.ink_step)
                        {
                            st.points.push(to);
                        }
                    }
                    ReadTool::Eraser => hit_pdf_strokes(f.snap, self.book.id, g.page, to, r.eraser_pt, &mut self.erasing),
                    ReadTool::Crop if far && !self.is_epub => {
                        let x0 = g.from[0].min(to[0]).clamp(0.0, sizes[k][0]);
                        let y0 = g.from[1].min(to[1]).clamp(0.0, sizes[k][1]);
                        let x1 = g.from[0].max(to[0]).clamp(0.0, sizes[k][0]);
                        let y1 = g.from[1].max(to[1]).clamp(0.0, sizes[k][1]);
                        if x1 - x0 > r.crop_min && y1 - y0 > r.crop_min {
                            let label = format!("第 {} 页框选截图", g.page + 1);
                            self.sel = Some(Sel { page: g.page, rects: vec![[x0, y0, x1 - x0, y1 - y0]], cfi: None, text: String::new(), quote: label, cropped: true });
                        }
                    }
                    ReadTool::Select if far => {
                        if let Some(layer) = layers.get(&g.page) {
                            self.sel = kb_reader::span(layer, g.from, to).map(|range| {
                                let rects = kb_reader::rects(layer, range.clone());
                                let cfi = epub.and_then(|e| e.cfi_at(g.page, &rects));
                                let wide = range.start.saturating_sub(CONTEXT)..(range.end + CONTEXT).min(layer.chars.len());
                                Sel {
                                    page: g.page,
                                    rects,
                                    cfi,
                                    text: kb_reader::quote(layer, range).trim().to_string(),
                                    quote: kb_reader::quote(layer, wide),
                                    cropped: false,
                                }
                            });
                        }
                    }
                    ReadTool::Crop | ReadTool::Select | ReadTool::TextNote => {}
                }
            }
        }

        // 这一松手结束的是一次选字拖动（下面 drag 就被取走了，先记下来）。
        let select_up = f.input.released && self.drag.as_ref().is_some_and(|g| g.tool == ReadTool::Select);
        if f.input.released {
            self.release(f, requests);
        }

        // 摘：回车，或「选中即摘」开着时松开够长的文字选区——同一条路，和点"摘"一样。
        let picked = select_up && self.sel.as_ref().is_some_and(|s| picks(self.pick, s));
        let mut crop = None;
        if self.text_draft.is_none() && (picked || (!self.search.open && f.input.key(Key::Enter))) && self.sel.is_some() {
            let (req, job) = self.trigger_excerpt(f.snap, false);
            requests.extend(req.map(|(rq, _)| rq));
            crop = job;
        }
        Touched { crop, picked }
    }

    /// 松手：收笔存起来、擦掉碰到的、默认态下单击已有摘录框就定位白板上的那张卡。
    fn release(&mut self, f: &PageIn, requests: &mut Vec<Request>) {
        let (r, d) = (&f.theme.ui.read, f.dpr);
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
}
