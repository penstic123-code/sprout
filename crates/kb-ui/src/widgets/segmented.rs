//! 分段：一条凹下去的槽（部件 segmented：托盘色 + well）等分成几档，当前档凸起（segmented_item 平放，
//! 写了 elev = "flat"，当前 = [ui.state.selected_flat] 的纸 + s-ctl）。选了第几档发 Picked，当前档由调用方持有。
//! 设置、日程、闪卡排序、白板聚焦的层数都是这一种。

use kb_scene::draw::{Align, Rect};

use crate::{
    Event, Flags, Icon, Id, geom,
    paint::fade,
    layout::{self, Axis, Item, Stack},
    ui::Ui,
};

impl Ui<'_> {
    pub fn segmented(&mut self, id: Id, rect: Rect, labels: &[&str], current: usize) {
        self.segmented_icons(id, rect, labels, &[], current);
    }

    /// 同 `segmented`，每档字前可以带图标（icons 按档对上，短了或 None 的那档只有字；图标靠左，字在剩下的地方居中，和带图标的按钮同一种排法）。
    pub fn segmented_icons(&mut self, id: Id, rect: Rect, labels: &[&str], icons: &[Option<Icon>], current: usize) {
        let tray = self.look("segmented", 0);
        let drawn = self.draw_box(id, rect, &tray);
        let inner = geom::inset(drawn, tray.padding * self.dpr);
        let cells = layout::stack(inner, Stack { axis: Axis::Row, gap: 0.0, padding: 0.0 }, &vec![Item::Grow(1.0); labels.len()]);
        for (i, (cell, label)) in cells.iter().zip(labels).enumerate() {
            let (r, drawn, s) = self.pressable(id.child(i), *cell, "segmented_item", Flags { selected: i == current, disabled: false });
            let pad = s.padding * self.dpr;
            match icons.get(i).copied().flatten() {
                Some(icon) => {
                    let side = self.size("icon")[0];
                    self.draw_icon(icon, [drawn[0] + pad, drawn[1], drawn[0] + pad + side, drawn[3]], fade(s.title.color.0, s.title.opacity * s.opacity));
                    self.draw_text([drawn[0] + pad + side, drawn[1], drawn[2], drawn[3]], pad, label, &s.title, s.opacity, Align::Center);
                }
                None => self.draw_text(drawn, pad, label, &s.title, s.opacity, Align::Center),
            }
            if r.clicked {
                self.emit(Event::Picked(id, i));
            }
        }
    }
}
