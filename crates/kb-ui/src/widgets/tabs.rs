//! 标签页：等宽排一行，选中的下面有一条线，线的位置走 kb-motion。

use kb_scene::draw::{Align, Rect};

use crate::{
    Event, Flags, Id,
    layout::{self, Axis, Item, Stack},
    ui::Ui,
};

impl Ui<'_> {
    pub fn tabs(&mut self, id: Id, rect: Rect, labels: &[&str], selected: usize) {
        let cells = layout::stack(rect, Stack { axis: Axis::Row, gap: 0.0, padding: 0.0 }, &vec![Item::Grow(1.0); labels.len()]);
        for (i, (cell, label)) in cells.iter().zip(labels).enumerate() {
            let tab = id.child(i);
            let (r, drawn, s) = self.pressable(tab, *cell, "tab", Flags { selected: i == selected, disabled: false });
            self.draw_text(drawn, s.padding * self.dpr, label, &s.title, s.opacity, Align::Center);
            if r.clicked {
                self.emit(Event::Picked(id, i));
            }
        }
        let Some(cell) = cells.get(selected) else { return };
        let mark = self.theme.ui_style("tab_mark", &[]);
        let inset = self.theme.ui_style("tab", &[]).padding * self.dpr;
        let h = mark.size[1] * self.dpr;
        let x0 = self.glide(id.part("mark0"), cell[0] + inset);
        let x1 = self.glide(id.part("mark1"), cell[2] - inset);
        self.draw_box(id.part("mark"), [x0, cell[3] - h, x1, cell[3]], &mark);
    }
}
