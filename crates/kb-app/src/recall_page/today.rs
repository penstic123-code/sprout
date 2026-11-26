//! 首页顶上今天这一行：到期总数（大数字 + "今天"）、按卡包的分段条和图例、"开始"（复习全部到期）。

use kb_scene::draw::{Align, Prim};
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Ui};

use super::{
    data::Decks,
    id,
    place::Places,
};
use crate::{measure::Measure, paint::{self, text, width}};

pub fn draw(ui: &mut Ui, theme: &Theme, m: &mut Measure, decks: &Decks, p: &Places, d: f32) {
    let today = theme.ui_style("recall_today", &[]);
    let mut out = Vec::new();
    let n = decks.due_total.to_string();
    let label_h = today.minor.line(d);
    let num_h = today.title.line(d);
    let y = (p.num[1] + p.num[3] - num_h - label_h) / 2.0;
    text(&mut out, theme, [p.num[0], y], p.num[2] - p.num[0], &n, &today.title, d, Align::Start);
    text(&mut out, theme, [p.num[0], y + num_h], p.num[2] - p.num[0], "今天", &today.minor, d, Align::Start);
    // 分段条：每个有到期的顶层包一段，宽按到期数分；段间 padding。图例在条下 band 处，一项一个小色块 + 名字 + 数。
    let bar = theme.ui_style("recall_bar", &[]);
    let due: Vec<_> = decks.top().filter(|k| k.due > 0).collect();
    let gap = bar.padding * d;
    let free = (p.bar[2] - p.bar[0]) - gap * due.len().saturating_sub(1) as f32;
    let total = due.iter().map(|k| k.due).sum::<usize>().max(1) as f32;
    let (mut x, mut lx) = (p.bar[0], p.bar[0]);
    let ly = p.bar[3] + bar.band * d - label_h / 2.0;
    for k in &due {
        let s = paint::style(theme, &["recall_bar"], Some(&k.color));
        let w = free * k.due as f32 / total;
        out.push(Prim::Fill { rect: [x, p.bar[1], x + w, p.bar[3]], radius: s.radius * d, corner: 1.0, color: s.fill.0 });
        x += w + gap;
        let key = paint::style(theme, &["recall_key"], Some(&k.color));
        let [kw, kh] = key.size.map(|v| v * d);
        let mid = ly + label_h / 2.0;
        out.push(Prim::Fill { rect: [lx, mid - kh / 2.0, lx + kw, mid + kh / 2.0], radius: key.radius * d, corner: 1.0, color: key.fill.0 });
        let label = format!("{}  {}", k.title, k.due);
        let at = lx + kw + gap * 2.0;
        text(&mut out, theme, [at, ly], p.page[2] - at, &label, &bar.minor, d, Align::Start);
        lx = at + width(m, theme, &label, &bar.minor) * d + gap * 4.0;
    }
    ui.prims(out);
    let flags = Flags { disabled: decks.due_total == 0, ..Flags::default() };
    ui.button_as(id("start"), p.start, Some(Icon::Play), "开始", "recall_start", flags);
}
