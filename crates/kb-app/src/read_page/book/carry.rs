//! 第一次拖选字或框图。只有再次按在已选的行内才拿起，行与行之间仍可重新选。
use kb_scene::draw::{Point, contains};
use kb_ui::Key;

use super::{Lay, ReadTool, Reading, rect_on};
use crate::{cross_drop::Source, overlays::PageIn};

#[derive(Default)]
pub(super) struct Carry {
    start: Option<Point>,
    lifted: bool,
    drop: Option<(Source, Point)>,
}

impl Reading {
    pub(super) fn on_selection(&self, lay: &Lay, p: Point) -> bool {
        let Some(sel) = &self.sel else { return false };
        if !matches!(self.tool, ReadTool::Select | ReadTool::Crop) || lay.page_at(p) != Some(sel.page) {
            return false;
        }
        let k = sel.page as usize;
        sel.rects.iter().any(|r| contains(rect_on(lay.shown[k], lay.sizes[k], *r), p))
    }

    /// 主窗口先排导航再画书页。跨过阈值的第一帧就带上当前指针，快拖时移动和松手可能在同一帧。
    pub(crate) fn preflight(&mut self, input: &kb_ui::Input, theme: &kb_theme::Theme, dpr: f32) -> Option<Source> {
        if !input.down && !input.released { return None; }
        let (start, p) = (self.carry.start?, input.pointer?);
        self.carry.lifted |= crate::press::beyond(start, p, theme, dpr);
        self.carrying()
    }

    pub(crate) fn carrying(&self) -> Option<Source> {
        if !self.carry.lifted { return None; }
        Some(if self.sel.as_ref()?.cropped { Source::Capture } else { Source::Excerpt })
    }

    pub(crate) fn take_drop(&mut self) -> Option<(Source, Point)> {
        self.carry.drop.take()
    }

    pub(in crate::read_page) fn cancel_carry(&mut self) -> bool {
        let active = self.carry.start.is_some() || self.carry.drop.is_some();
        self.carry = Carry::default();
        active
    }

    pub(super) fn carry_selection(&mut self, f: &PageIn, lay: &Lay, over: Option<Point>) -> bool {
        if f.input.pressed {
            self.cancel_carry();
            if let Some(p) = over.filter(|&p| p[1] > lay.top_bar_h && !self.on_overlay(p) && self.on_selection(lay, p)) {
                self.carry.start = Some(p);
                self.drag = None;
            }
        }
        let Some(start) = self.carry.start else { return false };
        if f.input.key(Key::Escape) {
            // 本帧末尾的 escape() 清掉拖动，保留选区。
            return true;
        }
        if let Some(p) = f.input.pointer {
            self.carry.lifted |= crate::press::beyond(start, p, f.theme, f.dpr);
            if f.input.released {
                if let Some(source) = self.carrying() {
                    self.carry.drop = Some((source, p));
                } else {
                    self.sel = None;
                }
            }
        }
        if f.input.released || !f.input.down {
            self.carry.start = None;
            self.carry.lifted = false;
        }
        true
    }
}
