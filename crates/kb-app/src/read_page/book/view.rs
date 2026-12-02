//! 阅读页怎么画（PAGE 层）：书页、摘录标注、笔迹、顶栏、搜索条、目录、选区动作条、样式面板、底栏工具。

use std::collections::{HashMap, HashSet};

use kb_domain::{
    Id,
    page_anchor::{At, PageAnchor},
};
use kb_reader::{OutlineItem, TextLayer, Tile};
use kb_scene::{
    draw::{Align, Prim, Rect},
    measure,
};
use kb_ui::{Cursor, Flags, Icon, Key, Ui, geom::contains};
use serde_json::json;

use super::{*, input::hit_pdf_strokes};
use crate::{
    layers::PAGE,
    ops::Request,
    overlays::PageIn,
    page_shell,
};

impl Reading {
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
                        self.text_draft = Some(TextDraft { page: k, at: from, text: String::new(), fresh: true, ending: false, rect: [bx, by, bx + bw, by + bh] });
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

        // 这一松手结束的是一次选字拖动（下面 drag 就被取走了，先记下来）。
        let select_up = f.input.released && self.drag.as_ref().is_some_and(|g| g.tool == ReadTool::Select);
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

        // 摘：回车，或「选中即摘」开着时松开够长的文字选区——同一条路，和点"摘"一样。
        let picked = select_up && self.sel.as_ref().is_some_and(|s| picks(self.pick, s));
        if self.text_draft.is_none()
            && (picked || (!self.search.open && f.input.key(Key::Enter)))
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
        let board_label = self.target.label().to_string();
        let board_r = [toc_r[0] - gap - w, b[1], toc_r[0] - gap, b[3]];
        let pick_r = [board_r[0] - gap - w, b[1], board_r[0] - gap, b[3]];
        let [pw, ph] = theme.ui_style("read_pages", &[]).size.map(|v| v * d);
        let pages_r = [pick_r[0] - gap - pw, mid - ph / 2.0, pick_r[0] - gap, mid + ph / 2.0];

        crate::page_head::back(ui, theme, id("back"), b, &mut self.measure);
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
        // 顶栏全是图标钮，名字悬停才出（落在钮下面；本书白板钮的名字就是当前目标白板的名字）。
        ui.icon_button_as(id("pick"), pick_r, Icon::Quote, "round_button", Flags { selected: self.pick, disabled: false });
        ui.icon_button_as(id("board_open"), board_r, Icon::Board, "round_button", Flags::default());
        ui.icon_button_as(id("toc"), toc_r, Icon::Rows, "round_button", Flags { selected: self.toc_open, disabled: false });
        ui.icon_button_as(id("search"), search_r, Icon::Search, "round_button", Flags { selected: self.search.open, disabled: false });
        let tag_gap = theme.ui_style("toolbar_note", &[]).padding * d + ui.size("toolbar_tag")[1];
        for (k, (rect, name)) in [(pick_r, theme.toolbar.tag("pick_take")), (board_r, board_label.as_str()), (toc_r, theme.toolbar.tag("toc")), (search_r, theme.toolbar.tag("read_search"))].into_iter().enumerate() {
            ui.hover_tag(id("top_tag").child(k), rect, [(rect[0] + rect[2]) / 2.0, rect[3] + tag_gap], name, "toolbar_tag", &mut self.measure);
        }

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
        Drawn { busy, picked, visible, requests, crop: crop_job, search_query: self.want_search.take() }
    }
}
