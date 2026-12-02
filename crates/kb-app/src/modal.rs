//! 模态框骨架（闪卡页的起名弹窗、选卡弹窗共用）：底纱 + 居中偏上的一张纸；点纸外面 = 取消（发调用方指定的那个 Clicked）。
//! 弹出层的淡入、占满平面、不点穿都在 kb-ui `popup`；纸里的内容由调用方画。纸的宽、离顶的位置是 `[ui.search]`、`[ui.search_at]`。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Ui, id::Id};

/// 纸的左边、顶边、宽（物理像素）：宽取 `[ui.search]` size[0]，窄窗口里两边各留一圈内边距；顶边取窗高的 `search_at.top`。
pub fn slot(theme: &Theme, win: [f32; 2], d: f32) -> (f32, f32, f32) {
    let s = theme.ui_style("search", &[]);
    let w = (s.size[0] * d).min(win[0] - 2.0 * s.padding * d);
    ((win[0] - w) / 2.0, win[1] * theme.ui.search_at.top, w)
}

/// 摆一个模态框：id 是弹层的名字，outside 是点外面时发出的 Clicked；f 画纸并返回纸的矩形。
pub fn modal(ui: &mut Ui, id: Id, win: [f32; 2], outside: Id, f: impl FnOnce(&mut Ui) -> Rect) -> Rect {
    ui.popup(id, Some(([0.0, 0.0, win[0], win[1]], "search_veil")), |ui| {
        let panel = f(ui);
        if ui.pressed_outside(panel) {
            ui.emit(Event::Clicked(outside));
        }
        panel
    })
}
