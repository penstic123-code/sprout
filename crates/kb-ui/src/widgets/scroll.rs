//! 竖着滚的一块：内容比框高时，指针在框里滚轮就上下走，滚到哪记在 UiState（按 id），画出来的裁到框里，右边一根滑块（部件 scroll）。
//! 内容由调用方在 f 里按"往上挪了多少"（物理像素）自己摆；框外的指针不算数（同 clipped）。

use kb_scene::draw::Rect;

use crate::{Id, geom, ui::Ui};

impl Ui<'_> {
    /// content：内容总高（物理像素）。f 拿到往上挪的量（物理像素，0 = 顶）。
    pub fn scroll<R>(&mut self, id: Id, rect: Rect, content: f32, f: impl FnOnce(&mut Self, f32) -> R) -> R {
        let max = (content - geom::height(rect)).max(0.0);
        let wheel = if self.reaches(rect) { self.input.wheel } else { 0.0 };
        let top = (self.st.scroll.get(&id).copied().unwrap_or(0.0) + wheel).clamp(0.0, max);
        self.st.scroll.insert(id, top);
        let out = self.clipped(rect, 0.0, |ui| f(ui, top));
        if max > 0.0 {
            let thumb = self.look("scroll", 0);
            let (w, h) = (thumb.size[0] * self.dpr, geom::height(rect) * geom::height(rect) / content);
            let y = rect[1] + (geom::height(rect) - h) * top / max;
            self.draw_box(id.part("scroll"), [rect[2] - w, y, rect[2], y + h], &thumb);
        }
        out
    }
}
