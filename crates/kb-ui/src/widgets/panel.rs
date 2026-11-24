//! 面板：标题行 + 内容，点标题行收起 / 展开。高度的变化走 kb-motion；内容按展开时的位置摆，
//! 裁在此刻的面板里，所以过渡中内容跟着边缘露出 / 盖住。收起状态记在 UiState 里，变化时发 Folded。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, geom, paint::fade, ui::Ui};

impl Ui<'_> {
    /// rect 是展开时的大小；返回此刻实际占的矩形。body 收到内容区。
    pub fn panel(&mut self, id: Id, rect: Rect, title: &str, body: impl FnOnce(&mut Ui<'_>, Rect)) -> Rect {
        let d = self.dpr;
        let folded = self.st.folded.get(&id).copied().unwrap_or(false);
        let head_h = self.size("panel_head")[1];
        let target = if folded { head_h } else { geom::height(rect) };
        let h = self.glide(id.part("h"), target);
        let shell = [rect[0], rect[1], rect[2], rect[1] + h];
        let panel = self.theme.ui_style("panel", &[]);
        self.draw_box(id, shell, &panel);

        let head = [shell[0], shell[1], shell[2], shell[1] + head_h];
        let (r, drawn, s) = self.pressable(id.part("head"), head, "panel_head", Flags::default());
        let pad = s.padding * d;
        let side = self.size("icon")[0];
        let icon = if folded { Icon::ChevronRight } else { Icon::ChevronDown };
        self.draw_icon(icon, [drawn[0] + pad, drawn[1], drawn[0] + pad + side, drawn[3]], fade(s.title.color.0, s.title.opacity * s.opacity));
        self.draw_text([drawn[0] + side + pad, drawn[1], drawn[2], drawn[3]], pad / 2.0, title, &s.title, s.opacity, Align::Start);
        if r.clicked {
            self.st.folded.insert(id, !folded);
            self.emit(Event::Folded(id, !folded));
        }
        if h > head_h {
            let m = panel.padding * d;
            let inner = [rect[0] + m, head[3], rect[2] - m, rect[3] - m];
            self.clipped([shell[0], head[3], shell[2], shell[3]], panel.radius * d, |ui| body(ui, inner));
        }
        shell
    }
}
