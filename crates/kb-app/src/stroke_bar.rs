//! 套索圈中笔迹后，笔迹上方（顶上放不下放下面）的一条小浮条：目前只有一颗「存为图片」钮（design/ink.md「存为图片」）。
//! 样子同浮条（`float_bar` 的纸、`float_btn` 的钮），名字悬停出（`[toolbar] tags` 的 `save_image`）。只摆控件、报点没点；
//! 圈中的卡有自己的浮条，两条都在时这一条放笔迹下面，不压在一起。占的地方登记进命中表（`layers::LINES`）。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, id::Id as UiId};

fn id(part: &str) -> UiId {
    UiId::new("stroke_bar").part(part)
}

pub struct In<'a> {
    pub theme: &'a Theme,
    /// 圈中笔迹合起来占的屏幕框；None = 这一帧不出（没圈中、拖动中……）。
    pub bounds: Option<Rect>,
    /// 同时圈中了卡：卡的浮条占着笔迹上方，这一条改放下面。
    pub with_cards: bool,
    pub d: f32,
    pub side: f32,
    pub win: [f32; 2],
}

#[derive(Default)]
pub struct StrokeBar {
    measure: crate::measure::Measure,
}

impl StrokeBar {
    pub fn frame(&mut self, ui: &mut Ui, a: &In) {
        let Some(sel) = a.bounds else { return };
        let (theme, d) = (a.theme, a.d);
        let st = theme.ui_style("float_bar", &[]);
        let (pad, reserve, gap) = (st.padding * d, st.size[0] * d, st.size[1] * d);
        let btn = ui.size("float_btn");
        let (w, h) = (btn[0] + pad * 2.0, btn[1] + pad * 2.0);
        let x0 = ((sel[0] + sel[2] - w) / 2.0).clamp(a.side + pad, (a.win[0] - w - pad).max(a.side + pad));
        let above = !a.with_cards && sel[1] - gap - h >= reserve;
        let y0 = if above { sel[1] - gap - h } else { (sel[3] + gap).min(a.win[1] - h - pad) };
        let bar: Rect = [x0, y0, x0 + w, y0 + h];
        ui.surface(id("bg"), bar, "float_bar");
        let r: Rect = [x0 + pad, y0 + pad, x0 + pad + btn[0], y0 + pad + btn[1]];
        ui.icon_button_as(id("save"), r, Icon::SaveImage, "float_btn", Flags::default());
        let tag = theme.toolbar.tag("save_image");
        ui.hover_tag(id("save").part("tag"), r, [(r[0] + r[2]) / 2.0, bar[1] - gap / 2.0], tag, "toolbar_tag", &mut self.measure);
    }
}

/// 这一帧点了「存为图片」没有。
pub fn save_clicked(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e, Event::Clicked(i) if *i == id("save")))
}
