//! 拖宽的记号（样子 lab/ai-demo.html 的 .edge / .rail / .wtag）：指着或拖着抓手时面板右边出一根墨线加中间一枚小把手；
//! 拖着时面板顶上多一条细轨（最窄、最宽各一颗刻度，到头变墨），指针旁多一枚写着宽度的签。全是记号，不登记命中；数在 `[ui.chat_edge*]`、`[ui.chat_rail*]`、`[ui.chat_width_tag]`。

use kb_scene::draw::{Point, Rect};

use crate::{Id, Layer, measure::Measure, paint::font_of, ui::Ui};

/// 拖着时才有的那部分：指针在哪、签上写什么、面板此刻的宽和范围（逻辑像素，刻度按它们摆）。
pub struct GripDrag<'a> {
    pub at: Point,
    pub label: &'a str,
    pub width: f32,
    pub min: f32,
    pub max: f32,
}

impl Ui<'_> {
    /// panel：面板的矩形（物理像素）；hot：指着或拖着；drag：拖着时的东西。
    pub fn grip_marks(&mut self, id: Id, panel: Rect, hot: bool, drag: Option<GripDrag>, m: &mut dyn Measure) {
        if !hot && drag.is_none() {
            return;
        }
        let d = self.dpr;
        let (line, handle) = (self.look("chat_edge", 0), self.look("chat_edge_handle", 0));
        let x = panel[2];
        let (top, bottom) = (panel[1] + line.padding * d, panel[3] - line.padding * d);
        let w = line.size[0] * d;
        self.draw_box(id.part("edge"), [x - w / 2.0, top, x + w / 2.0, bottom], &line);
        let (hw, hl) = (handle.size[0] * d, handle.size[1] * d);
        let cy = (top + bottom) / 2.0;
        self.draw_box(id.part("handle"), [x - hw / 2.0, cy - hl / 2.0, x + hw / 2.0, cy + hl / 2.0], &handle);
        let Some(g) = drag else { return };
        self.layer(Layer::POPUP, |ui| {
            let rail = ui.look("chat_rail", 0);
            let y = panel[1] - rail.padding * d;
            let (x0, x1) = (panel[0], panel[0] + g.max * d);
            ui.draw_box(id.part("rail"), [x0, y, x1, y + rail.size[1] * d], &rail);
            let tick = |ui: &mut Ui, name: &str, at: f32, on: bool| {
                let s = ui.look("chat_rail_tick", if on { 1 << 2 } else { 0 });
                let (tw, th) = (s.size[0] * d, s.size[1] * d);
                let cy = y + rail.size[1] * d / 2.0;
                ui.draw_box(id.part(name), [at - tw / 2.0, cy - th / 2.0, at + tw / 2.0, cy + th / 2.0], &s);
            };
            tick(ui, "min", x0 + g.min * d, g.width <= g.min);
            tick(ui, "max", x0 + g.max * d, g.width >= g.max);
            let tag = ui.look("chat_width_tag", 0);
            let tw = (m.width(g.label, font_of(&tag.title, &ui.theme.global.font), tag.title.size, tag.title.weight, tag.title.tracking) * d).ceil() + tag.padding * d * 2.0;
            let (left, top) = (g.at[0] + tag.band * d, g.at[1] + tag.band * d);
            let rect = [left, top, left + tw, top + tag.size[1] * d];
            ui.surface(id.part("tag"), rect, "chat_width_tag");
            ui.label(rect, g.label, "chat_width_tag");
        });
    }
}

