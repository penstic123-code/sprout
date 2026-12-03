//! 状态小面板：一块贴着触发钮的小纸条（菜单的纸和行：主题 [ui.menu]、[ui.menu_item]），上面是一行淡字头、几行字、可选一颗底部按钮。
//! 整理钮的进度和结果用（chat/organize.rs）。画在弹出层，和菜单一样：点外面或按 Esc 发 Picked(id.part("away"), 0)，只有它自己响应指针；
//! 点有去处的行发 Picked(id, 行号)，点底部按钮发 Clicked(id.part("stop"))。开不开由调用方持有。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, geom, ui::Ui};

/// 一行：字，点了有没有去处（没有就只是一行字，不悬停、不发事件）。
pub struct PopRow<'a> {
    pub text: &'a str,
    pub go: bool,
}

impl Ui<'_> {
    /// anchor：触发钮；area：能放小面板的区域（一般是整窗）；stop：底部按钮的字（没有就没有这一行）。
    pub fn status_pop(&mut self, id: Id, anchor: Rect, area: Rect, head: Option<&str>, rows: &[PopRow], stop: Option<&str>) {
        let panel = self.look("menu", 0);
        let item_h = self.size("menu_item")[1];
        let m = panel.padding * self.dpr;
        let lines = head.is_some() as usize + rows.len() + stop.is_some() as usize;
        let size = [panel.size[0] * self.dpr, lines as f32 * item_h + 2.0 * m];
        let popup = geom::place([anchor[2], anchor[1], anchor[0], anchor[3] + m], size, area);
        if self.take_escape() || self.pressed_outside(popup) {
            self.emit(Event::Picked(id.part("away"), 0));
            return;
        }
        self.popup(id.part("popup"), None, |ui| {
            ui.draw_box(id.part("paper"), popup, &panel);
            let mut y = popup[1] + m;
            let mut next = || {
                let row = [popup[0] + m, y, popup[2] - m, y + item_h];
                y += item_h;
                row
            };
            if let Some(text) = head {
                let row = next();
                let pad = ui.look("menu_item", 0).padding * ui.dpr;
                ui.label([row[0] + pad, row[1], row[2], row[3]], text, "chat_status");
            }
            for (i, r) in rows.iter().enumerate() {
                let row = next();
                if !r.go {
                    let rs = ui.look("menu_item", 0);
                    ui.draw_text(row, rs.padding * ui.dpr, r.text, &rs.title, rs.opacity, Align::Start);
                    continue;
                }
                let (rr, rd, rs) = ui.pressable(id.child(i), row, "menu_item", Flags::default());
                ui.draw_text(rd, rs.padding * ui.dpr, r.text, &rs.title, rs.opacity, Align::Start);
                if rr.clicked {
                    ui.emit(Event::Picked(id, i));
                }
            }
            if let Some(text) = stop {
                ui.button_as(id.part("stop"), next(), Some(Icon::Stop), text, "menu_item", Flags::default());
            }
            popup
        });
    }
}
