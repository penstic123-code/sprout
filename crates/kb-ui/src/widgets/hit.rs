//! 画面归调用方的点按块（抽屉面、卡、色点、白板托盘的把手）：命中、点击、指针、悬停过渡和别的控件同一套，
//! 但这里不画它的样子，只把部件过渡后的当前值交回去（`_hover` / `_selected` 写在主题里），调用方照着画。
//! 只要一层浅底的整行不用它：直接摆一颗 `hit_row` 钮（先摆钮、后画字，底就垫在字下面）。

use kb_scene::draw::Rect;
use kb_theme::NodeStyle;

use crate::{Cursor, Event, Flags, Id, ui::Ui};

impl Ui<'_> {
    /// 先调这个、再画（返回的样子决定怎么画）。cursor：指着它时的指针（抽屉、色点是手；卡是箭头）。点了发 Clicked。
    pub fn hit(&mut self, id: Id, rect: Rect, part: &str, flags: Flags, cursor: Cursor) -> NodeStyle {
        let r = self.interact_as(id, rect, !flags.disabled, cursor);
        // 键盘走到它时的焦点圈（[ui.hit]），和别的控件一样看得见。
        if r.focused {
            let ring = self.look("hit", 1 << 1);
            self.draw_box(id, rect, &ring);
        }
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
        self.style(id.part(part), part, &r, flags)
    }
}
