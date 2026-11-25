//! 调色盘的两种小块（kb-app paint_bar.rs 摆）：纸色块是一小方纸，皮肤小样是一张缩小的卡。
//! 两种都是白板上的纸，所以都借白板的画法（sheet.rs、miniature.rs），不在这里另画一套；控件只管命中、状态和"当前"的那道下划线。
//! 当前的那块：样式 mark 给一道细墨线（长、粗，gap 是离块下沿的距离），平时长为 0 不画。

use kb_scene::{
    draw::{Color, Prim, Rect},
    miniature, sheet,
};
use kb_theme::{NodeStyle, Rgba};

use crate::{Event, Flags, Id, paint::fade, ui::Ui};

impl Ui<'_> {
    /// 纸色块：颜色 color 的一小方纸（纸边、接触影、圆角取部件 paint_chip）。
    pub fn paper_chip(&mut self, id: Id, rect: Rect, color: Color, flags: Flags) {
        let (clicked, r, s) = self.chip(id, rect, "paint_chip", flags);
        self.with_painter(id.0, s.opacity, |p| sheet::paint(p, r, &s, Rgba(color), [0.0, 0.0], false));
        self.underline(r, &s);
        if clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 皮肤小样：功能 kind 的卡换成皮肤 skin（None = 功能的默认皮肤）的样子（部件 skin_chip）。
    pub fn skin_chip(&mut self, id: Id, rect: Rect, kind: &str, skin: Option<&str>, flags: Flags) {
        let (clicked, r, s) = self.chip(id, rect, "skin_chip", flags);
        let (theme, dpr) = (self.theme, self.dpr);
        miniature::paint(self.sink(), theme, kind, skin, r, dpr, s.opacity, id.0);
        self.underline(r, &s);
        if clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 命中 + 状态样式，不画底（纸自己画）。返回（点了没有、实际占的矩形、当前样式）。
    fn chip(&mut self, id: Id, rect: Rect, part: &str, flags: Flags) -> (bool, Rect, NodeStyle) {
        let r = self.interact(id, rect, !flags.disabled);
        let s = self.style(id, part, &r, flags);
        (r.clicked, self.placed(rect, &s), s)
    }

    fn underline(&mut self, r: Rect, s: &NodeStyle) {
        let d = self.dpr;
        let ([len, w], gap) = (s.mark.size.map(|v| v * d), s.mark.gap * d);
        if len > 0.0 && w > 0.0 {
            let x = (r[0] + r[2]) / 2.0;
            let y = r[3] + gap;
            self.sink().push(Prim::Fill { rect: [x - len / 2.0, y, x + len / 2.0, y + w], radius: 0.0, color: fade(s.mark.color.0, s.opacity) });
        }
    }
}
