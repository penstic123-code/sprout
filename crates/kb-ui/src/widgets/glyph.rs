//! 数据图标按钮和色点按钮（手绘工具条的弹出块用）：图标是主题给的折线（画笔、贴纸自带），色点是一个实心圆。
//! 外观同 icon_button，选中、悬停照旧。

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

    /// 色点：按钮中间一个实心圆，直径是图标框的大小。
    pub fn swatch(&mut self, id: Id, rect: Rect, color: Color, flags: Flags) {
        let (r, drawn, _) = self.pressable(id, rect, "icon_button", flags);
        let [cx, cy] = geom::center(drawn);
        let rad = self.theme.ui_style("icon", &[]).size[0] * self.dpr / 2.0;
        let ring: Vec<Point> = (0..24).map(|k| k as f32 / 24.0 * std::f32::consts::TAU).map(|a| [cx + rad * a.cos(), cy + rad * a.sin()]).collect();
        self.sink().push(Prim::Poly { rings: vec![ring], color });
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
