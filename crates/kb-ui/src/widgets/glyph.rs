//! 手绘工具条的弹出块用的几种按钮：贴纸图标（主题给的折线）、画笔样条（调用方按配方画好的图元）、色点（一个实心圆）。
//! 外观同 icon_button，悬停照旧；弹出块里的样条和色点用自己的部件（`[ui.ink_pick]`、`[ui.ink_dot]`），选中时样条下一条短墨线、色点外一圈墨线。

use kb_scene::draw::{Color, Point, Prim, Rect};

use crate::{Event, Flags, Id, geom, paint::fade, ui::Ui};

impl Ui<'_> {
    /// lines：单位方块（0–1）里的折线。
    pub fn glyph_button(&mut self, id: Id, rect: Rect, lines: &[Vec<Point>], flags: Flags) {
        let (r, drawn, s) = self.pressable(id, rect, "icon_button", flags);
        self.draw_lines(lines, drawn, fade(s.title.color.0, s.title.opacity * s.opacity));
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 画笔样条按钮：prims 是调用方在按钮里画好的样条；part 决定外观（弹出块用 ink_pick）。
    /// 样式带 `mark` 时在按钮底边里画一条短墨线（选中状态把 mark 的长度放出来）。
    pub fn stroke_button(&mut self, id: Id, rect: Rect, part: &str, prims: Vec<Prim>, flags: Flags) {
        let (r, drawn, s) = self.pressable(id, rect, part, flags);
        self.sink().extend(prims);
        let ([len, w], gap) = (s.mark.size.map(|v| v * self.dpr), s.mark.gap * self.dpr);
        if len > 0.05 && w > 0.05 {
            let (cx, y1) = (geom::center(drawn)[0], drawn[3] - gap);
            let bar = vec![[cx - len / 2.0, y1 - w], [cx + len / 2.0, y1 - w], [cx + len / 2.0, y1], [cx - len / 2.0, y1]];
            self.sink().push(Prim::Poly { rings: vec![bar], color: s.mark.color.0 });
        }
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 色点：按钮中间一个实心圆，直径是图标框的大小；选中的外圈由 ink_dot 的描边画。
    pub fn swatch(&mut self, id: Id, rect: Rect, color: Color, flags: Flags) {
        let (r, drawn, _) = self.pressable(id, rect, "ink_dot", flags);
        let [cx, cy] = geom::center(drawn);
        let rad = self.look("icon", 0).size[0] * self.dpr / 2.0;
        let ring: Vec<Point> = (0..24).map(|k| k as f32 / 24.0 * std::f32::consts::TAU).map(|a| [cx + rad * a.cos(), cy + rad * a.sin()]).collect();
        self.sink().push(Prim::Poly { rings: vec![ring], color });
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
