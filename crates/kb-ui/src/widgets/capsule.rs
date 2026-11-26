//! 选项胶囊（浮条第二级的卡面、边框、标题装饰、字号、区域样式，ui-redesign.md「白板编辑规矩」浮条）：一枚写着样字的小胶囊，
//! 胶囊本身就是那个样子——底色、边线、标题装饰（荧光笔 / 下划线 / 页签）、字的颜色和大小都取 `look`（调用方按这个选项合好的一张卡的样式）。
//! 外观取部件 `[ui.float_cap]`（悬停、选中照旧），look 只改底色、边、装饰、字色；宽高由调用方给。
//! 样字只有一两个字符，不为它接排版库：字宽按字数估，估算倍数 em 和页签缩小倍数 band 都在 `[ui.float_cap]`。

use kb_scene::{
    draw::{Align, Prim, Rect},
    pencil,
};
use kb_theme::NodeStyle;

use crate::{Event, Flags, Id, geom, paint::fade, ui::Ui};

impl Ui<'_> {
    /// text_scale：字号相对部件字号的倍数（"字号"那组选项用，其余传 1）。
    pub fn capsule(&mut self, id: Id, rect: Rect, label: &str, look: &NodeStyle, text_scale: f32, flags: Flags) {
        let (r, drawn, s) = self.pressable(id, rect, "float_cap", flags);
        let (em, tab_k) = (s.em, s.band);
        let d = self.dpr;
        let op = s.opacity;
        let radius = (s.radius * d).min(geom::width(drawn).min(geom::height(drawn)) / 2.0);
        let inner = geom::inset(drawn, s.padding * d);
        let inner_radius = (radius - s.padding * d).max(0.0);
        // 底色透明（卡面"无色"的那几种）就不盖，露出胶囊自己的底。
        if look.fill.0[3] > 0.0 {
            self.sink().push(Prim::Fill { rect: inner, radius: inner_radius, corner: 1.0, color: fade(look.fill.0, op) });
        }
        pencil::ring(self.sink(), inner, inner_radius, 1.0, fade(look.stroke.color.0, op), look.stroke.width * d);
        let mut t = s.title;
        t.size *= text_scale;
        t.color = look.title.color;
        // 标题装饰按字的位置画（行框 = 字号 × 行高，band 是行框里的上下位置）。
        let line = t.size * t.line_height * d;
        let mid = geom::center(inner);
        let (w, top) = (label.chars().count() as f32 * t.size * em * d, mid[1] - line / 2.0);
        let hl = &look.hl;
        let x0 = mid[0] - w / 2.0;
        if hl.mark.0[3] > 0.0 {
            self.sink().push(Prim::Fill { rect: [x0 - hl.pad * d, top + line * hl.band[0], x0 + w + hl.pad * d, top + line * hl.band[1]], radius: 0.0, corner: 1.0, color: fade(hl.mark.0, op) });
        }
        if hl.line > 0.0 {
            let y = top + line * hl.band[0];
            self.sink().push(Prim::Fill { rect: [x0, y, x0 + w, y + hl.line * d], radius: 0.0, corner: 1.0, color: fade(hl.color.0, op) });
        }
        if hl.tab[0] > 0.0 && hl.tab[1] > 0.0 {
            let (tw, th) = (hl.tab[0] * d * tab_k, hl.tab[1] * d * tab_k);
            self.sink().push(Prim::Fill { rect: [inner[0] + hl.tab_x * d * tab_k, inner[1] - th / 2.0, inner[0] + hl.tab_x * d * tab_k + tw, inner[1] + th / 2.0], radius: th / 2.0, corner: 1.0, color: fade(hl.color.0, op) });
        }
        self.draw_text(inner, 0.0, label, &t, op, Align::Center);
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}
