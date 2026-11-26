//! 表格组件（design/views.md「表格组件」）：格子是组件自己的数据（kb-domain sheet.rs）。画法不另写：数据转成 `Feed`，
//! 交给视图的 `table` 画法（view/table.rs），外框和样式也取视图 `table` 的那一份，所以主题里没有 `[component.sheet]`。
//! 自己只多两样：格子的落点（点它就打字）和右上、左下两颗"＋"（加列、加行）。

use kb_domain::{sheet as data, view::Show};
use kb_theme::Theme;

use crate::{
    components::{
        view::{self, table},
        BuildCx, Component, Hit,
    },
    draw::{Align, Prim, Rect},
    measure,
};

pub struct SheetCard;

/// 表格右边留给"加列"的一列、下面接着最后一行的"加行"：都是一行高（`band`）见方。
fn grid(body: Rect, pitch: f32) -> Rect {
    [body[0], body[1], body[2] - pitch, body[3]]
}

impl Component for SheetCard {
    fn kind(&self) -> &'static str {
        data::KIND
    }

    fn size(&self, _data: &str, theme: &Theme) -> [f32; 2] {
        view::style(theme, Show::Table).size
    }

    fn build(&self, d: &str, cx: &BuildCx, out: &mut Vec<Prim>) {
        // 数据坏了就不画：命令层写进去的总是合法的，坏数据只可能来自手改的库。
        let Ok(s) = serde_json::from_str::<data::Sheet>(d) else { return };
        let st = view::style(cx.theme, Show::Table);
        let (r, k) = (cx.rect, cx.k);
        let mut p = view::painter(out, cx, &st);
        view::paper(&mut p, &st, r, k, &s.title);
        if !view::readable(&st, cx) {
            return;
        }
        let (b, pitch) = (view::body(r, &st, k), st.band * k);
        let feed = s.feed();
        let g = grid(b, pitch);
        table::paint(&feed, g, &st, &mut p);
        for (at, _) in plus(&feed, g, b, k, &st) {
            let w = measure::width("+", st.tag.size, st.tag.tracking) * k;
            p.text("+", &st.tag, at[0] + (pitch - w) / 2.0, at[1] + (pitch - st.tag.size * st.tag.line_height * k) / 2.0, pitch, Align::Start, 1.0);
        }
    }

    fn hits(&self, d: &str, cx: &BuildCx) -> Vec<(Rect, Hit)> {
        let Ok(s) = serde_json::from_str::<data::Sheet>(d) else { return Vec::new() };
        let st = view::style(cx.theme, Show::Table);
        if !view::readable(&st, cx) {
            return Vec::new();
        }
        let (b, pitch) = (view::body(cx.rect, &st, cx.k), st.band * cx.k);
        let feed = s.feed();
        let g = grid(b, pitch);
        let mut out: Vec<(Rect, Hit)> = table::cells(&feed, g, &st, cx.k)
            .into_iter()
            .map(|(rect, i, j)| (rect, Hit::Cell(cx.id, s.rows[i].key.clone(), s.cols[j].key.clone())))
            .collect();
        out.extend(plus(&feed, g, b, cx.k, &st).into_iter().map(|(at, col)| ([at[0], at[1], at[0] + pitch, at[1] + pitch], if col { Hit::AddCol(cx.id) } else { Hit::AddRow(cx.id) })));
        out
    }
}

/// 两颗"＋"的左上角（是不是加列）：加列在列头那行的最右，加行在最后一行下面、放得下才有。
fn plus(feed: &kb_domain::view::Feed, g: Rect, b: Rect, k: f32, st: &kb_theme::NodeStyle) -> Vec<([f32; 2], bool)> {
    let pitch = st.band * k;
    let y = table::cells(feed, g, st, k).iter().map(|c| c.0[3]).fold(g[1] + pitch, f32::max);
    let mut out = vec![([b[2] - pitch, b[1]], true)];
    if y + pitch <= b[3] {
        out.push(([b[0], y], false));
    }
    out
}
