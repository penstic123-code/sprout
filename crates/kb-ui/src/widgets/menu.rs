//! 菜单：触发器（显示当前项）+ 弹出列表。弹出时整个平面登记在弹出层（hits.rs），只有菜单自己响应指针；
//! 点别处（包括触发器）或按 Esc 收起，不触发被点的东西，收起的那一帧也一样（命中表用上一帧的）。
//! 当前项由调用方持有，选中时发 Picked。触发器是一颗胶囊钮（部件 button），弹出的是一张纸条（menu：纸 + s-float，行悬停垫内嵌色）。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, Key, Layer, geom, hits::EVERYWHERE, paint::fade, ui::Ui};

impl Ui<'_> {
    pub fn menu(&mut self, id: Id, rect: Rect, items: &[&str], current: Option<usize>, disabled: bool) {
        let (r, drawn, s) = self.pressable(id, rect, "button", Flags { selected: false, disabled });
        let pad = s.padding * self.dpr;
        let label = current.and_then(|i| items.get(i)).copied().unwrap_or("");
        self.draw_text(drawn, pad, label, &s.title, s.opacity, Align::Start);
        let side = self.size("icon")[0];
        let chevron = [drawn[2] - pad - side, drawn[1], drawn[2] - pad, drawn[3]];
        self.draw_icon(Icon::ChevronDown, chevron, fade(s.title.color.0, s.title.opacity * s.opacity));
        if r.clicked {
            self.st.open = if self.st.open == Some(id) { None } else { Some(id) };
        }
        if self.st.open != Some(id) {
            return;
        }

        let panel = self.look("menu", 0);
        let item_h = self.size("menu_item")[1];
        let m = panel.padding * self.dpr;
        let popup = [rect[0], rect[3] + m, rect[2], rect[3] + m + items.len() as f32 * item_h + 2.0 * m];
        let outside = self.input.pointer.is_none_or(|p| !geom::contains(popup, p));
        if self.input.key(Key::Escape) || (self.input.pressed && outside) {
            self.st.open = None;
            return;
        }
        self.layer(Layer::POPUP, |ui| {
            ui.claim(EVERYWHERE);
            ui.draw_box(id.part("popup"), popup, &panel);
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
                    ui.draw_icon(Icon::Check, [rd[2] - pad - side, rd[1], rd[2] - pad, rd[3]], fade(rs.title.color.0, rs.title.opacity * rs.opacity));
                }
                if rr.clicked {
                    ui.emit(Event::Picked(id, i));
                    ui.st.open = None;
                }
            }
        });
    }
}
