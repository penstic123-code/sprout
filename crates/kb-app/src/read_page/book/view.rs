//! 阅读页一帧（PAGE 层）：分屏缝拖动、书区几何和滚动、回到上次那页 / 回跳，然后按层把各块画出来：
//! 书页（pages.rs）· 顶栏 · 搜索条 · 目录 · 选区动作条 · 样式面板和底栏。指针在书页上的事在 touch.rs。

use std::collections::HashMap;

use kb_reader::{OutlineItem, TextLayer};
use kb_scene::draw::{Prim, Rect};
use kb_ui::{Cursor, Ui, geom::contains};

use super::*;
use crate::{layers::PAGE, ops::Request, overlays::PageIn};

impl Reading {
    /// 画这一帧（PAGE 层）。
    pub fn frame(&mut self, ui: &mut Ui, f: &PageIn, sizes: &[[f32; 2]], layers: &HashMap<u32, TextLayer>, marks: &[Mark], outline: &[OutlineItem]) -> Drawn {
        let (r, d, theme) = (&f.theme.ui.read, f.dpr, f.theme);
        self.area.reduced = f.reduced;
        self.flashing.reduced = f.reduced;
        self.drag_edge(ui, f);

        let mut tr = theme.transition("read_half");
        if self.dragging_edge {
            tr.ms = 0.0; // 拖着缝时跟手，不过渡
        }
        let area = self.area.drive(0, column_split(f.win, self.split_ratio(r.split)), tr, f.now);
        let is_wide = (area[2] - area[0]) >= f.win[0] * r.wide;
        let laid = pages(r, area, sizes, is_wide, d);
        let most = (laid.last().map_or(0.0, |l| l[3] + r.top * d) - f.win[1]).max(0.0);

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
            self.scroll = top - f.win[1] * r.focus;
        }
        let over = f.input.pointer.filter(|&p| contains(area, p) && ui.top(p) == PAGE && !self.dragging_edge && !self.on_edge);
        let in_toc = self.toc_open && f.input.pointer.is_some_and(|p| self.toc_rect.is_some_and(|rc| contains(rc, p)));
        if over.is_some() && !in_toc {
            self.scroll += f.input.wheel;
        }
        self.scroll = self.scroll.clamp(0.0, most);
        let shown: Vec<Rect> = laid.iter().map(|l| [l[0], l[1] - self.scroll, l[2], l[3] - self.scroll]).collect();
        let visible: Vec<u32> = (0..shown.len() as u32).filter(|&k| shown[k as usize][3] > 0.0 && shown[k as usize][1] < f.win[1]).collect();
        let lay = Lay { area, shown, visible, sizes, top_bar_h: r.top * r.top_bar_ratio * d };

        self.pending_draw.retain(|(rev, _)| *rev == f.snap.rev);
        self.pending_erase.retain(|(rev, _)| *rev == f.snap.rev);
        let mut requests = Vec::new();
        let touched = self.touch(f, &lay, layers, over, &mut requests);

        // 回跳的那一笔写到哪了（0 → 1）。
        let flash = self.flash.map(|n| (n, self.flashing.drive_from(0, 0.0, 1.0, theme.transition("excerpt_flash"), f.now)));
        self.draw_pages(ui, f, &lay, marks, flash);

        // 右缘极细分隔线（不画多余拖动提示，仅鼠标移上去变双箭头）
        if !self.full {
            ui.prims([Prim::Fill { rect: [area[2] - d, 0.0, area[2], f.win[1]], radius: 0.0, corner: 1.0, color: theme.ui_style("read_floor", &[]).fill.0 }]);
        }

        // 顶栏；读到哪页变了记一次。
        let top = top_bar::place(theme, d, area);
        let current = lay.visible.iter().find(|&&k| lay.shown[k as usize][3] > f.win[1] * r.focus).map_or(0, |k| k + 1);
        if let Place::At(saved) = self.place
            && current > 0
            && current != saved
        {
            self.place = Place::At(current);
            requests.push(Request::Reading(Some((self.book.id, current))));
        }
        self.draw_top_bar(ui, theme, &top, current, sizes.len());

        self.search.panel_rect = None;
        self.search.input_rect = None;
        if self.search.open {
            let bar = search_bar::place(r, d, area, top.search[2], top.back[3] + top.gap);
            self.draw_search_bar(ui, &bar);
        }

        self.toc_rect = None;
        if self.toc_open {
            let tr = toc::place(r, d, area, lay.top_bar_h, f.win[1], ui.size("list_item")[1]);
            self.draw_toc(ui, r, d, tr, outline, marks);
        }

        self.bar_rect = None;
        if let Some(sel) = self.sel.as_ref()
            && let Some(rc_page) = lay.shown.get(sel.page as usize)
            && let Some(sz_page) = sizes.get(sel.page as usize)
            && !sel.rects.is_empty()
        {
            let none = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
            let bb = sel.rects.iter().map(|x| rect_on(*rc_page, *sz_page, *x)).fold(none, |b, s| [b[0].min(s[0]), b[1].min(s[1]), b[2].max(s[2]), b[3].max(s[3])]);
            let bar = sel_bar::place(theme, d, &lay, bb, f.win[1]);
            self.draw_sel_bar(ui, theme, d, &bar);
        }

        // 底栏的位置先定（样式面板在它正上方）；先画面板再画底栏。
        self.style_pop_rect = None;
        let dock = dock::place(ui, theme, d, area);
        self.dock_rect = Some(dock.dock);
        self.draw_style_pop(ui, theme, d, &dock);
        self.draw_dock(ui, theme, d, &dock);

        // 正在输入的 T 文字标注底框
        if let Some(td) = &self.text_draft {
            ui.surface(id("text_draft_bg"), td.rect, "chat_input");
        }

        // 指针：分屏右缘是左右箭头；书页上的摘录框是手，选字是 I 形，拿着别的工具是十字（栏、面板上的钮前面都报过了）。
        if self.dragging_edge || self.on_edge {
            ui.cursor_hold(Cursor::ResizeEw);
        } else if let Some(p) = over.filter(|&p| p[1] > lay.top_bar_h && !self.on_overlay(p))
            && let Some(rc) = lay.shown.iter().find(|rc| contains(**rc, p))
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
        Drawn { busy, picked: touched.picked, visible: lay.visible, requests, crop: touched.crop, search_query: self.want_search.take() }
    }

    /// 分屏右缘自由拖拽调整阅读区宽度（指针移到缝上才变左右双箭头）。缝上盖着更高的层（聊天、弹层）时不算在缝上；
    /// 缝右边是白板（BASE 层），所以只排除比 PAGE 高的，不要求正好是 PAGE。
    fn drag_edge(&mut self, ui: &Ui, f: &PageIn) {
        let r = &f.theme.ui.read;
        let edge_x = f.win[0] * self.split_ratio(r.split);
        let slop = r.edge_slop * f.dpr;
        self.on_edge = f.input.pointer.is_some_and(|p| (p[0] - edge_x).abs() <= slop && p[1] >= 0.0 && p[1] <= f.win[1] && ui.top(p) <= PAGE);
        if !f.input.down {
            self.dragging_edge = false;
        } else if self.dragging_edge
            && let Some(p) = f.input.pointer
        {
            let next = (p[0] / f.win[0].max(1.0)).clamp(SPLIT_MIN, 1.0);
            self.split = Some(next);
            self.full = next >= FULL_AT;
        } else if f.input.pressed && self.on_edge {
            self.dragging_edge = true;
            self.full = false;
        }
    }
}
