//! 进度组件怎么画（roadmap P5 包 ②）：一张小卡，标题一行；有明确分母时右上角写"2 / 5"、下面一条进度条，
//! 没有分母就不画条（未知进度不猜百分比），只写状态。样子全部来自主题 [component.progress] 和 [component.progress_<状态>]。
//! 白板上的组件和聊天里的进度卡都走这里，只是尺寸单位不同。

use kb_domain::progress::{self, Progress};
use kb_theme::Theme;

use crate::{
    components::{BuildCx, Component},
    draw::{Align, Prim},
    measure,
    painter::Painter,
    path,
};

pub struct ProgressCard;

impl Component for ProgressCard {
    fn kind(&self) -> &'static str {
        progress::KIND
    }

    fn size(&self, _data: &str, theme: &Theme) -> [f32; 2] {
        theme.component_style(progress::KIND, "").size
    }

    fn build(&self, data: &str, cx: &BuildCx, out: &mut Vec<Prim>) {
        // 数据坏了就不画：命令层写进去的总是合法的，坏数据只可能来自手改的库。
        let Ok(p) = serde_json::from_str::<Progress>(data) else { return };
        let st = cx.theme.component_style(progress::KIND, p.state.key());
        let (r, k) = (cx.rect, cx.k);
        let center = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        let g = &cx.theme.global;
        let mut pt = Painter { out, k, dpr: cx.dpr, corner_min: cx.theme.lod.corner * cx.dpr, pencil: &cx.theme.pencil, seed: cx.seed, opacity: st.opacity, anchor: center, font: &g.font, font_mono: &g.font_mono, doodles: &cx.theme.doodle, dry: false };
        let card = path::rect(r, st.radius * k);
        pt.fill(&card, st.fill, st.fill_mode);
        pt.line(&card, st.stroke.color, st.stroke.width * cx.dpr, st.stroke.dash.0, 0);

        let pad = st.padding * k;
        let (x0, x1) = (r[0] + pad, r[2] - pad);
        let mut y = r[1] + pad;
        // 右上角：分子分母，或者没有分母时的状态词。
        let corner = match (p.done, p.total) {
            (Some(d), Some(t)) => format!("{d} / {t}"),
            _ => p.state.word().to_string(),
        };
        let cw = measure::width(&corner, st.body.size, st.body.tracking) * k;
        pt.text(&corner, &st.body, x1 - cw, y, cw + pad, Align::Start, st.body.max_lines);
        let title_h = pt.text(&p.title, &st.title, x0, y, (x1 - x0 - cw - pad).max(0.0), Align::Start, st.title.max_lines);
        y += title_h + pad / 2.0;
        if let Some(f) = p.fraction() {
            let h = st.band * k;
            pt.fill(&path::rect([x0, y, x1, y + h], h / 2.0), st.fill2, st.fill_mode);
            if f > 0.0 {
                let bar = path::rect([x0, y, x0 + (x1 - x0) * f, y + h], h / 2.0);
                pt.fill(&bar, st.accent, st.fill_mode);
            }
            y += h + pad / 2.0;
            // 有分母时状态词写在条下面。
            pt.text(p.state.word(), &st.tag, x0, y, x1 - x0, Align::Start, st.tag.max_lines);
        } else if let Some(last) = p.evidence.last() {
            // 没有分母：下面一行写最近一条证据，说明凭什么是这个状态。
            pt.text(&last.note, &st.tag, x0, y, x1 - x0, Align::Start, st.tag.max_lines);
        }
    }
}
