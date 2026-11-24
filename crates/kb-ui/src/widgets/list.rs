//! 列表：可滚动，虚拟化——只为看得见的行出图元，几万行也一样快。选中行由调用方持有，点行发 Picked。
//! DrawList 还没有裁剪图元，所以被边缘切到一半的行不画（整行进入才出现）；有了 Clip 后改成裁剪。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Id, geom, ui::Ui};

impl Ui<'_> {
    /// label 只对看得见的行调用。
    pub fn list(&mut self, id: Id, rect: Rect, count: usize, selected: Option<usize>, label: &dyn Fn(usize) -> String) {
        let frame = self.theme.ui_style("list", &[]);
        self.draw_box(id, rect, &frame);
        let d = self.dpr;
        let inner = geom::inset(rect, frame.padding * d);
        let row_h = self.size("list_item")[1];
        let content = count as f32 * row_h;
        let max = (content - geom::height(inner)).max(0.0);
        let hover = self.st.open.is_none() && self.input.pointer.is_some_and(|p| geom::contains(rect, p));
        let wheel = if hover { self.input.wheel } else { 0.0 };
        let offset = (self.st.scroll.get(&id).copied().unwrap_or(0.0) + wheel).clamp(0.0, max);
        self.st.scroll.insert(id, offset);

        let first = (offset / row_h).floor() as usize;
        let last = (((offset + geom::height(inner)) / row_h).ceil() as usize).min(count);
        for i in first..last {
            let y = inner[1] + i as f32 * row_h - offset;
            if y < inner[1] || y + row_h > inner[3] {
                continue;
            }
            let row = [inner[0], y, inner[2], y + row_h];
            let (r, drawn, s) = self.pressable(id.child(i), row, "list_item", Flags { selected: selected == Some(i), disabled: false });
            self.draw_text(drawn, s.padding * d, &label(i), &s.title, s.opacity, Align::Start);
            if r.clicked {
                self.emit(Event::Picked(id, i));
            }
        }
        if max > 0.0 {
            let thumb = self.theme.ui_style("scroll", &[]);
            let w = thumb.size[0] * d;
            let h = geom::height(inner) * geom::height(inner) / content;
            let y = inner[1] + (geom::height(inner) - h) * offset / max;
            self.draw_box(id.part("scroll"), [inner[2] - w, y, inner[2], y + h], &thumb);
        }
    }
}
