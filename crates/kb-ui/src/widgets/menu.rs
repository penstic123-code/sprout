//! 菜单：触发器（显示当前项，`drop_trigger`）+ 弹出列表。弹出的是一个弹出层（`popup`，淡入）：只有菜单自己响应指针；
//! 点别处（包括触发器）或按 Esc 收起，不触发被点的东西，收起的那一帧也一样（命中表用上一帧的）。
//! 摆位走 `geom::place`：触发器下方左对齐，放不下翻到上面 / 改右对齐，再夹进 area，贴不到窗口边。
//! 当前项由调用方持有，选中时发 Picked。弹出的是一张纸条（menu：纸 + s-float，行悬停垫内嵌色）。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, geom, ui::Ui};

impl Ui<'_> {
    /// area：能放菜单的区域（一般是整窗）。
    pub fn menu(&mut self, id: Id, rect: Rect, area: Rect, items: &[&str], current: Option<usize>, disabled: bool) {
        let open = self.st.open == Some(id);
        let label = current.and_then(|i| items.get(i)).copied().unwrap_or("");
        if self.drop_trigger(id, rect, label, open, disabled) {
            self.st.open = if open { None } else { Some(id) };
        }
        if self.st.open != Some(id) {
            return;
        }

        let panel = self.look("menu", 0);
        let item_h = self.size("menu_item")[1];
        let m = panel.padding * self.dpr;
        let size = [rect[2] - rect[0], items.len() as f32 * item_h + 2.0 * m];
        let popup = geom::place([rect[2], rect[1], rect[0], rect[3] + m], size, area);
        if self.take_escape() || self.pressed_outside(popup) {
            self.st.open = None;
            return;
        }
        self.popup(id.part("popup"), None, |ui| {
            ui.draw_box(id.part("paper"), popup, &panel);
            for (i, text) in items.iter().enumerate() {
                let y = popup[1] + m + i as f32 * item_h;
                let row = [popup[0] + m, y, popup[2] - m, y + item_h];
                let flags = Flags { selected: current == Some(i), disabled: false };
                let (rr, rd, rs) = ui.pressable(id.child(i), row, "menu_item", flags);
                let pad = rs.padding * ui.dpr;
                ui.draw_text(rd, pad, text, &rs.title, rs.opacity, Align::Start);
                // 当前项右边一个勾（和触发器的下拉箭头同一列）。
                if flags.selected {
                    let side = ui.size("icon")[0];
                    ui.draw_icon(Icon::Check, [rd[2] - pad - side, rd[1], rd[2] - pad, rd[3]], rs.title.color.alpha(rs.title.opacity * rs.opacity));
                }
                if rr.clicked {
                    ui.emit(Event::Picked(id, i));
                    ui.st.open = None;
                }
            }
            popup
        });
    }
}
