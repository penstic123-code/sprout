//! 复习页的小件和结束页：右上进度点（多了换细条）、右下已做堆、结束页三堆（厚度跟张数走，落下时错开）+ 张数 / 分钟一行。
//! 摆放来自 study_place.rs；样子是 [ui.study_dot]、[ui.study_pile]，数在 [recall.study]。

use kb_motion::Motion;
use kb_scene::draw::{Align, Prim};
use kb_theme::Theme;
use kb_ui::Ui;

use super::{look, study::{GRADES, Item}, study_place::Places};
use crate::measure::Measure;

/// 进度点：评过的、当前的（长一点）、没到的三种颜色，从右往左贴着右边；超过 dots_max 张换成一道细条（评过的比例）。
pub fn dots(out: &mut Vec<Prim>, theme: &Theme, p: &Places, items: &[Item], at: usize, d: f32) {
    let r = &theme.recall.study;
    let s = theme.ui_style("study_dot", &[]);
    let (dot, on, gap) = (r.dot * d, r.dot_on * d, r.dot_gap * d);
    let n = items.len();
    let y = p.dots[1];
    if n as f32 > r.dots_max {
        let w = (p.dots[2] - p.dots[0]) / 2.0;
        let h = dot / 2.0;
        let bar = [p.dots[2] - w, y + h / 2.0, p.dots[2], y + h * 1.5];
        let done = items.iter().filter(|i| i.grade.is_some()).count() as f32 / n as f32;
        out.push(Prim::Fill { rect: bar, radius: h / 2.0, corner: 1.0, color: s.accent.0 });
        out.push(Prim::Fill { rect: [bar[0], bar[1], bar[0] + w * done, bar[3]], radius: h / 2.0, corner: 1.0, color: s.fill2.0 });
        return;
    }
    let total = n.saturating_sub(1) as f32 * (dot + gap) + on;
    let mut x = p.dots[2] - total;
    for (i, it) in items.iter().enumerate() {
        let (w, color) = if i == at { (on, s.fill2.0) } else if it.grade.is_some() { (dot, s.fill.0) } else { (dot, s.accent.0) };
        out.push(Prim::Fill { rect: [x, y, x + w, y + dot], radius: dot / 2.0, corner: 1.0, color });
        x += w + gap;
    }
}

/// 右下已做堆：一张小卡（有评过的才出现），左边写张数。
pub fn pile(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, p: &Places, done: usize, d: f32) {
    if done == 0 {
        return;
    }
    let s = theme.ui_style("study_pile", &[]);
    look::sheet(out, p.pile, &s, d);
    let n = done.to_string();
    let w = look::width(m, theme, &n, &s.minor) * d;
    let lh = look::line(&s.minor, d);
    look::text(out, theme, [p.pile[0] - w - lh, p.pile[3] - lh * 1.5], w + 1.0, &n, &s.minor, d, Align::Start);
}

/// 结束页：三堆从上面落下（kb-motion，堆间错开一点：后面的堆起点高一点），下面图标 + 名字 + 张数；再下面张数 / 分钟一行。
pub fn end(ui: &mut Ui, theme: &Theme, motion: &mut Motion<f32>, p: &Places, counts: [usize; 3], minutes: usize, now: f64, d: f32) {
    let r = &theme.recall.study;
    let s = theme.ui_style("study_pile", &[]);
    let sp = theme.transition("settle");
    let mut out = Vec::new();
    let mut icons = Vec::new();
    let layer = r.end_layer * d;
    for (i, (base, n)) in p.ends.iter().zip(counts).enumerate() {
        // 落下：从上面 (i + 1) 个堆高处出发，所以后面的堆晚一点落定。
        let key = kb_ui::Id::new("study").part("end").child(i).0;
        let drop = motion.drive_from(key, -(base[3] - base[1]) * (i + 1) as f32, 0.0, sp, now);
        let layers = (n as f32).min(r.end_layers) as usize;
        for k in (0..layers.max(1)).rev() {
            let dy = k as f32 * layer;
            look::sheet(&mut out, [base[0], base[1] - dy + drop, base[2], base[3] - dy + drop], &s, d);
        }
        let top = (layers.max(1) - 1) as f32 * layer;
        let ic = look::line(&s.title, d) * 0.8;
        let (cx, cy) = ((base[0] + base[2]) / 2.0, (base[1] + base[3]) / 2.0 - top + drop);
        icons.push(([cx - ic / 2.0, cy - ic / 2.0, cx + ic / 2.0, cy + ic / 2.0], GRADES[i].3));
        // 堆下：图标 + 名字 + 大数字，居中。
        let label = format!("{}  {}", GRADES[i].2, n);
        look::text(&mut out, theme, [base[0], base[3] + r.end_row * d / 2.0], base[2] - base[0], &label, &s.title, d, Align::Center);
    }
    let total: usize = counts.iter().sum();
    let line = format!("{total} 张      {minutes} 分钟");
    look::text(&mut out, theme, [p.stats[0], p.stats[1]], p.stats[2] - p.stats[0], &line, &s.body, d, Align::Center);
    ui.prims(out);
    for (rect, icon) in icons {
        ui.icon(rect, icon, "study_pile");
    }
}
