//! 分段：一条凹下去的槽（部件 segmented：托盘色 + well）等分成几档，当前档凸起（segmented_item 平放，
//! 写了 elev = "flat"，当前 = [ui.state.selected_flat] 的纸 + s-ctl）。选了第几档发 Picked，当前档由调用方持有。
//! 设置、日程、闪卡排序、白板聚焦的层数都是这一种。

use kb_scene::draw::{Align, Rect};

use crate::{
    Event, Flags, Id, geom,
    layout::{self, Axis, Item, Stack},
    ui::Ui,
};

impl Ui<'_> {
    pub fn segmented(&mut self, id: Id, rect: Rect, labels: &[&str], current: usize) {
        let tray = self.look("segmented", 0);
        let drawn = self.draw_box(id, rect, &tray);
        let inner = geom::inset(drawn, tray.padding * self.dpr);
        let cells = layout::stack(inner, Stack { axis: Axis::Row, gap: 0.0, padding: 0.0 }, &vec![Item::Grow(1.0); labels.len()]);
        for (i, (cell, label)) in cells.iter().zip(labels).enumerate() {
            let (r, drawn, s) = self.pressable(id.child(i), *cell, "segmented_item", Flags { selected: i == current, disabled: false });
            self.draw_text(drawn, s.padding * self.dpr, label, &s.title, s.opacity, Align::Center);
            if r.clicked {
                self.emit(Event::Picked(id, i));
            }
        }
    }
}
