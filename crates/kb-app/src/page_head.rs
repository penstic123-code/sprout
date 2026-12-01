//! 页首的返回钮：每一页同一个画法（圆钮 [ui.round_button]，名字悬停才出）。
//! 放哪由各页自己的摆放函数定，点了发 `Event::Clicked(id)`；点了去哪由 escape.rs 的"回上一页"定，各页不自己决定。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Measure, Ui, id::Id as UiId};

/// 在 rect 里画返回钮（悬停出"返回"小签，落在钮下面）。
pub fn back(ui: &mut Ui, theme: &Theme, id: UiId, rect: Rect, m: &mut dyn Measure) {
    ui.icon_button_as(id, rect, Icon::ChevronLeft, "round_button", Flags::default());
    // 小签的锚点在签的下边：钮下面隔一个签高再放签。
    let tag = ui.size("toolbar_tag")[1];
    ui.hover_tag(id.part("tag"), rect, [(rect[0] + rect[2]) / 2.0, rect[3] + 2.0 * tag], theme.toolbar.tag("back"), "toolbar_tag", m);
}
