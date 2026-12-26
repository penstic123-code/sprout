//! 复习页的小件和结束页：右上进度字（3 / 6）、右下已做堆、结束页三堆（厚度跟张数走，落下时错开）+ 张数 / 分钟一行。
//! 摆放来自 study_place.rs；样子是 [ui.study_progress]、[ui.study_pile]，数在 [recall.study]。

use kb_motion::Motion;
use kb_scene::draw::{Align, Prim};
use kb_theme::Theme;
use kb_ui::Ui;

use super::{study::{GRADES, Item}, study_place::Places};
use crate::{measure::Measure, paint};

/// 仅在读取失败时替代题面，返回和换题照常可用。
pub fn retry(ui: &mut Ui, theme: &Theme, p: &Places, msg: &str, id: kb_ui::Id, d: f32) {
    let s = theme.ui_style("study_pile", &[]);
    let gap = theme.recall.study.grade_gap * d;
    let h = p.ok[3] - p.ok[1];
    let top = (p.card[1] + p.card[3] - h - gap - s.body.line(d)) / 2.0;
    let mut out = Vec::new();
    paint::text(&mut out, theme, [p.card[0], top], p.card[2] - p.card[0], msg, &s.body, d, Align::Center);
    ui.prims(out);
    let y = top + s.body.line(d) + gap;
    ui.button_as(id, [p.ok[0], y, p.ok[2], y + h], None, "重试", "recall_start", kb_ui::Flags::default());
}

/// 右上进度字“3 / 6”：现在做第几张（评过几张 + 1，不超过总数）/ 一共几张；贴着右边。跳过的卡留在队里，所以数的是评过的，不是翻到第几页。
pub fn progress(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, p: &Places, items: &[Item], d: f32) {
    let s = theme.ui_style("study_progress", &[]);
    let done = items.iter().filter(|i| i.grade.is_some()).count();
    let label = format!("{} / {}", (done + 1).min(items.len()), items.len());
    let w = paint::width(m, theme, &label, &s.minor) * d;
    let lh = s.minor.line(d);
    let mid = (p.progress[1] + p.progress[3]) / 2.0;
    paint::text(out, theme, [p.progress[2] - w, mid - lh / 2.0], w + 1.0, &label, &s.minor, d, Align::Start);
}

/// 右下已做堆：一张小卡（有评过的才出现），左边写张数。
pub fn pile(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, p: &Places, done: usize, d: f32) {
    if done == 0 {
        return;
    }
    let s = theme.ui_style("study_pile", &[]);
    paint::sheet(out, p.pile, &s, d);
    let n = done.to_string();
    let w = paint::width(m, theme, &n, &s.minor) * d;
    let lh = s.minor.line(d);
    paint::text(out, theme, [p.pile[0] - w - lh, p.pile[3] - lh * 1.5], w + 1.0, &n, &s.minor, d, Align::Start);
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
            paint::sheet(&mut out, [base[0], base[1] - dy + drop, base[2], base[3] - dy + drop], &s, d);
        }
        let top = (layers.max(1) - 1) as f32 * layer;
        let ic = s.title.line(d) * 0.8;
        let (cx, cy) = ((base[0] + base[2]) / 2.0, (base[1] + base[3]) / 2.0 - top + drop);
        icons.push(([cx - ic / 2.0, cy - ic / 2.0, cx + ic / 2.0, cy + ic / 2.0], GRADES[i].3));
        // 堆下：图标 + 名字 + 大数字，居中。
        let label = format!("{}  {}", GRADES[i].2, n);
        paint::text(&mut out, theme, [base[0], base[3] + r.end_row * d / 2.0], base[2] - base[0], &label, &s.title, d, Align::Center);
    }
    let total: usize = counts.iter().sum();
    // 不足一分钟不写时长（“0 分钟”像没记录）。
    let line = if minutes > 0 { format!("{total} 张      {minutes} 分钟") } else { format!("{total} 张") };
    paint::text(&mut out, theme, [p.stats[0], p.stats[1]], p.stats[2] - p.stats[0], &line, &s.body, d, Align::Center);
    ui.prims(out);
    for (rect, icon) in icons {
        ui.icon(rect, icon, "study_pile");
    }
}
