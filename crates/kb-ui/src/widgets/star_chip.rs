//! 星芒片（design/ai-demo.md「目标白板」）：输入框上方那一排最前面的一枚，星芒 + 目标白板的短名。没选目标时安静（`[ui.chat_target]`），
//! 选了以后点亮（`_selected`）、末尾多一个 ×。点片发 `Clicked(id)`（调用方开菜单），点 × 发 `Clicked(id.part("x"))`。
//! 宽按字量出（`star_chip_width`），后面的选中小片接着排（chips.rs `chips_layout` 的 lead）。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, measure::Measure, paint::font_of, ui::Ui};

/// 星芒片的宽（排版单位；字宽向上取整再多一点，同 chips.rs）：内边距 + 星芒 + 半个内边距 + 字 + （点亮时 × 和它前面的空）+ 内边距；不超过 size[0]。
pub fn star_chip_width(ui: &mut Ui, label: &str, lit: bool, m: &mut dyn Measure) -> f32 {
    let (s, x, icon) = (ui.look("chat_target", 0), ui.look("chat_chip_x", 0), ui.look("icon", 0));
    let text = m.width(label, font_of(&s.title, &ui.theme.global.font), s.title.size, s.title.weight, s.title.tracking).ceil() + 1.0;
    let tail = if lit { s.band + x.size[0] } else { 0.0 };
    let pad = s.padding;
    (pad + icon.size[0] + pad / 2.0 + text + tail + pad).min(s.size[0])
}

impl Ui<'_> {
    /// 画星芒片：rect 是片（物理像素，宽来自 `star_chip_width`）。
    pub fn star_chip(&mut self, id: Id, rect: Rect, label: &str, lit: bool) {
        // × 先登记命中：它压在片上，按下时该归它。
        let x = self.look("chat_chip_x", 0);
        let (xw, xh) = (x.size[0] * self.dpr, x.size[1] * self.dpr);
        let pad = self.look("chat_target", 0).padding * self.dpr;
        let xr = [rect[2] - pad - xw, (rect[1] + rect[3] - xh) / 2.0, rect[2] - pad, (rect[1] + rect[3] + xh) / 2.0];
        let close = lit.then(|| self.interact(id.part("x"), xr, true));
        let (r, drawn, s) = self.pressable(id, rect, "chat_target", Flags { selected: lit, disabled: false });
        let side = self.size("icon")[0];
        let left = drawn[0] + pad;
        self.draw_icon(Icon::Spark, [left, drawn[1], left + side, drawn[3]], s.accent.alpha(s.opacity));
        let end = if lit { xr[0] - s.band * self.dpr } else { drawn[2] - pad };
        self.draw_text([left + side + pad / 2.0, drawn[1], end, drawn[3]], 0.0, label, &s.title, s.opacity, Align::Start);
        if let Some(c) = close {
            let st = self.style(id.part("x"), "chat_chip_x", &c, Flags::default());
            let b = self.draw_box(id.part("x"), xr, &st);
            self.draw_icon(Icon::Close, crate::geom::inset(b, st.padding * self.dpr), st.title.color.alpha(st.title.opacity * st.opacity));
            if c.clicked {
                self.emit(Event::Clicked(id.part("x")));
            }
        }
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }
}

impl Ui<'_> {
    /// 星芒菜单 / 白板列表开着时每帧调：按在 keep 这几块外面、或按 Esc，发 `Picked(id.part("away"), 0)`（调用方收起）。
    /// keep 里放菜单和星芒片本身：点星芒片是"再点一下收起"，交给它自己的点击，不先被这里收掉又被点开。
    pub fn away(&mut self, id: Id, keep: &[Rect]) {
        let inside = self.input.pointer.is_some_and(|p| keep.iter().any(|r| crate::geom::contains(*r, p)));
        if (self.input.pressed && !inside) || self.input.key(crate::Key::Escape) {
            self.emit(Event::Picked(id.part("away"), 0));
        }
    }
}
