//! 分隔线：宽大于高画横线，否则画竖线，穿过矩形正中。

use kb_scene::draw::{Prim, Rect};

use crate::{geom, paint::fade, ui::Ui};

impl Ui<'_> {
    pub fn divider(&mut self, rect: Rect) {
        let s = self.theme.ui_style("divider", &[]);
        let [cx, cy] = geom::center(rect);
        let points = if geom::width(rect) >= geom::height(rect) { vec![[rect[0], cy], [rect[2], cy]] } else { vec![[cx, rect[1]], [cx, rect[3]]] };
        let (color, width) = (fade(s.stroke.color.0, s.opacity), s.stroke.width * self.dpr);
        self.sink().push(Prim::Line { points, color, width });
    }
}
