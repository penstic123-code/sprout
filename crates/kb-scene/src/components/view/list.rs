//! 列表画法（design/views.md）：按查询的排序一行一张卡。左边一个方框（勾 → done），标题，右边截止日期。
//! 放不下的最后一行写"还有 N 张"。点标题聚焦那张卡，点方框写 done。行的版面和标题在 rows.rs（同待办）。

use kb_domain::view::Show;

use crate::{
    components::Hit,
    draw::{Align, Rect},
    measure,
    painter::Painter,
};

use super::{parts, rows, Drawing, Vx};

pub struct List;

/// 方框边长、方框和标题的间距。
fn metrics(vx: &Vx) -> (f32, f32) {
    (parts::box_side(vx.st, vx.cx.k), vx.st.padding * vx.cx.k / 2.0)
}

impl Drawing for List {
    fn show(&self) -> Show {
        Show::List
    }

    fn build(&self, vx: &Vx, p: &mut Painter) {
        let (st, k) = (vx.st, p.k);
        let (side, gap) = metrics(vx);
        let (lines, more) = rows::lay(vx, side, gap);
        let pitch = parts::pitch(st, k);
        for (i, l) in lines.iter().enumerate() {
            let [x0, y, x1, _] = l.rect;
            let sub = i as u32 * 4;
            if i > 0 {
                parts::sep(p, st, x0, x1, y, sub);
            }
            parts::check(p, st, [x0, y + (pitch - side) / 2.0], rows::done(l.row), sub + 1);
            // 右边的截止日期先量宽，标题让出这块。
            let due = l.row.prop("due").map(parts::text_of);
            let due_w = due.as_deref().map_or(0.0, |d| measure::width(d, st.tag.size, st.tag.tracking) * k);
            if let Some(d) = &due {
                p.text(d, &st.tag, x1 - due_w, parts::text_top(&st.tag, k, y, pitch), due_w + st.padding * k, Align::Start, 1.0);
            }
            rows::title(p, st, l, (x1 - l.text_x - due_w - gap).max(0.0), sub + 2);
        }
        rows::more(p, st, more);
    }

    fn hits(&self, vx: &Vx) -> Vec<(Rect, Hit)> {
        let (side, gap) = metrics(vx);
        rows::hits(vx, &rows::lay(vx, side, gap).0)
    }
}
