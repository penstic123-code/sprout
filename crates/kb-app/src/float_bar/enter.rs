//! 角上的圆钮（ui-redesign.md「打开 / 进入」：钮 30px，离角 10px）：选中文件夹 / 区域时右上角里面的"进入"（点它和双击一样飞进去），
//! 聚焦看的卡右上角的"展开"（focus_view.rs）同一个摆法。
//! 大小和离角都在主题 `[ui.enter_btn]`（size 是钮，padding 是离角）。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Ui, id::Id as UiId};

/// 摆在 sel（选中物的屏幕矩形）的右上角里面。
pub fn button(ui: &mut Ui, theme: &Theme, id: UiId, sel: Rect, icon: Icon, d: f32) {
    let off = theme.ui_style("enter_btn", &[]).padding * d;
    let size = ui.size("enter_btn");
    let rect = [sel[2] - off - size[0], sel[1] + off, sel[2] - off, sel[1] + off + size[1]];
    ui.icon_button_as(id, rect, icon, "enter_btn", Flags::default());
    ui.claim(rect);
}
