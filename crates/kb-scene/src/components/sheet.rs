//! 表格组件（design/views.md「表格组件」）：格子是组件自己的数据（kb-domain sheet.rs）。画法不另写：数据转成 `Feed`，
//! 交给视图的 `table` 画法（view/table.rs），外框和样式也取视图 `table` 的那一份，所以主题里没有 `[component.sheet]`。
//! 自己只多两样：格子的落点（点它就打字）和右上、左下两颗"＋"（加列、加行）。

use std::sync::Arc;

use kb_domain::{sheet as data, view::{Feed, Show}};
use kb_theme::Theme;

use crate::{
    components::{
        view::{self, table},
        BuildCx, Component, Hit,
    },
    draw::{Align, Prim, Rect},
    measure,
};

/// 解析好的表格：数据和由它转成的行（解析时转一次，每帧只画）。
struct SheetCard {
    sheet: data::Sheet,
    feed: Feed,
}

pub fn parse(d: &str) -> Option<Arc<dyn Component>> {
    let sheet: data::Sheet = serde_json::from_str(d).ok()?;
    let feed = sheet.feed();
    Some(Arc::new(SheetCard { sheet, feed }))
}

/// 表格右边留给"加列"的一列、下面接着最后一行的"加行"：都是一行高（`band`）见方。
fn grid(body: Rect, pitch: f32) -> Rect {
    [body[0], body[1], body[2] - pitch, body[3]]
}

impl Component for SheetCard {
    fn size(&self, theme: &Theme) -> [f32; 2] {
        view::style(theme, Show::Table).size
    }

    fn paint(&self, cx: &BuildCx, out: &mut Vec<Prim>, hits: &mut Vec<(Rect, Hit)>) {
        let (s, feed) = (&self.sheet, &self.feed);
        let st = view::style(cx.theme, Show::Table);
        let (r, k) = (cx.rect, cx.k);
        let mut p = view::painter(out, cx, &st);
        view::paper(&mut p, &st, r, k, &s.title);
        if !view::readable(&st, cx) {
            return;
        }
        let (b, pitch) = (view::body(r, &st, k), st.band * k);
        let g = grid(b, pitch);
        let l = table::paint(feed, g, &st, &mut p);
        hits.extend(l.cells().map(|(rect, i, j)| (rect, Hit::Cell(cx.id, s.rows[i].key.clone(), s.cols[j].key.clone()))));
        // 两颗"＋"：加列在列头那行的最右，加行在最后一行下面、放得下才有。
        let y = l.cells().map(|c| c.0[3]).fold(g[1] + pitch, f32::max);
        let plus = std::iter::once(([b[2] - pitch, b[1]], true)).chain((y + pitch <= b[3]).then_some(([b[0], y], false)));
        let w = measure::width("+", st.tag.size, st.tag.tracking) * k;
        for (at, col) in plus {
            p.text("+", &st.tag, at[0] + (pitch - w) / 2.0, at[1] + (pitch - st.tag.line(k)) / 2.0, pitch, Align::Start, 1.0);
            hits.push(([at[0], at[1], at[0] + pitch, at[1] + pitch], Hit::Add(cx.id, col)));
        }
    }
}
