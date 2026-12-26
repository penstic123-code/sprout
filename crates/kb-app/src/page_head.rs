//! 页首的返回钮：每一页同一个画法（圆钮 [ui.round_button]，名字悬停才出）。
//! 放哪由各页自己的摆放函数定，点了发 `Event::Clicked(id)`；点了去哪由 escape.rs 的"回上一页"定，各页不自己决定。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Measure, Ui, id::Id as UiId};

/// 在 rect 里画返回钮（悬停出"返回"小签，落在钮下面）。
pub fn back(ui: &mut Ui, theme: &Theme, id: UiId, rect: Rect, m: &mut dyn Measure) {
    back_as(ui, theme, id, rect, "round_button", m);
}

/// 同 `back`，钮的样子取部件 part（闪卡包内、聚焦看里的返回钮有自己的大小，名字和小签都是同一个）。
pub fn back_as(ui: &mut Ui, theme: &Theme, id: UiId, rect: Rect, part: &str, m: &mut dyn Measure) {
    ui.icon_button_as(id, rect, Icon::ChevronLeft, part, Flags::default());
    tag_below(ui, theme, id.part("tag"), rect, theme.toolbar.tag("back"), m);
}

/// 图标钮的悬停名字，落在钮下面（全程序一处：钮和小签隔 `[ui.toolbar_note]` 的 padding）。
pub fn tag_below(ui: &mut Ui, theme: &Theme, id: UiId, rect: Rect, name: &str, m: &mut dyn Measure) {
    // 小签的锚点在签的下边：钮下面隔一个空隙再放一个签高。
    let at = [(rect[0] + rect[2]) / 2.0, rect[3] + tag_gap(ui, theme) + ui.size("toolbar_tag")[1]];
    ui.hover_tag(id, rect, at, name, "toolbar_tag", m);
}

/// 同 `tag_below`，悬停热区仍是按钮，提示落在整条工具栏上方。
pub fn tag_above(ui: &mut Ui, theme: &Theme, id: UiId, rect: Rect, bar: Rect, name: &str, m: &mut dyn Measure) {
    ui.hover_tag(id, rect, [(bar[0] + bar[2]) / 2.0, bar[1] - tag_gap(ui, theme)], name, "toolbar_tag", m);
}

fn tag_gap(ui: &Ui, theme: &Theme) -> f32 {
    theme.ui_style("toolbar_note", &[]).padding * ui.dpr()
}
