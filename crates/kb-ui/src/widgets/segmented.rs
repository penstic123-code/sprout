//! 分段：一条凹下去的槽（部件 segmented：托盘色 + well）等分成几档，当前档凸起（segmented_item 平放，
//! 写了 elev = "flat"，当前 = [ui.state.selected_flat] 的纸 + s-ctl）。选了第几档发 Picked，当前档由调用方持有。
//! 设置、日程、白板聚焦的层数都是这一种。

use kb_scene::draw::{Align, Prim, Rect};

use crate::{
    Event, Flags, Id, geom,
    layout::{self, Axis, Item, Stack},
    ui::Ui,
};

impl Ui<'_> {
    pub fn segmented(&mut self, id: Id, rect: Rect, labels: &[&str], current: usize) {
        self.segmented_dotted(id, rect, labels, current, &[]);
    }

    /// 同 `segmented`，每档字的左边可以有一粒小点（`dots[i]` 是点的部件名，圆点的大小、间距、颜色都在那个部件里：size[0] 直径、padding 离字多远、fill 颜色；
    /// 空串或没给 = 没有点）。返回每档的矩形，调用方好在上面挂悬停名。
    pub fn segmented_dotted(&mut self, id: Id, rect: Rect, labels: &[&str], current: usize, dots: &[&str]) -> Vec<Rect> {
        let tray = self.look("segmented", 0);
        let drawn = self.draw_box(id, rect, &tray);
        let inner = geom::inset(drawn, tray.padding * self.dpr);
        let cells = layout::stack(inner, Stack { axis: Axis::Row, gap: 0.0, padding: 0.0 }, &vec![Item::Grow(1.0); labels.len()]);
        for (i, (cell, label)) in cells.iter().zip(labels).enumerate() {
            let (r, drawn, s) = self.pressable(id.child(i), *cell, "segmented_item", Flags { selected: i == current, disabled: false });
            self.draw_text(drawn, s.padding * self.dpr, label, &s.title, s.opacity, Align::Center);
            if let Some(part) = dots.get(i).filter(|p| !p.is_empty()) {
                let dot = self.theme.ui_style(part, &[]);
                let (dia, gap) = (dot.size[0] * self.dpr, dot.padding * self.dpr);
                let x = (drawn[0] + drawn[2] - self.text_width("segmented_item", label)) / 2.0 - gap - dia;
                let y = (drawn[1] + drawn[3] - dia) / 2.0;
                self.prims(vec![Prim::Fill { rect: [x, y, x + dia, y + dia], radius: dia, corner: 1.0, color: dot.fill.0 }]);
            }
            if r.clicked {
                self.emit(Event::Picked(id, i));
            }
        }
        cells
    }
}
