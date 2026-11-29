//! 录音卡的波形（design/canvas-objects.md「三种新对象的样子」）：内容区下面一条画的线（[pencil.brush]）描出波形，高 band；
//! 下面一行元信息"录音 · 03:12"（功能名 + 时长，样式 tag，标签级 tag 不显示就不写）；播放时一颗朱红小点（accent）沿波形走，
//! 这是这张卡唯一的红。波形和时长由界面在后台探测好（kb-app media_probe.rs）、每帧随 Ui 交进来；还没探测好画一道平的线。
//! 标签级把 band 改小（皮肤数据），波形自然缩成一笔。

use std::{collections::HashMap, sync::Arc};

use kb_theme::{FillMode, NodeStyle};

use super::{Decoration, Geo, Info};
use crate::{
    content::Content,
    draw::{Align, Point, Rect},
    painter::Painter,
    path::{self, polyline},
    slots::{self, shown},
};

pub struct Wave;

/// 一段录音探测出来的样子：整段压成的峰值（0–1，个数是主题 [wave] points）和时长（秒）。
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub peaks: Vec<f32>,
    pub secs: f32,
}

/// 探测好的录音：文件在知识库里的相对路径（`Content::media`）→ 它的样子。
pub type Shapes = HashMap<Arc<str>, Shape>;

/// 界面交给白板与编辑页的声音状态：探测好的表、正在放（或暂停在）哪个文件、进度 0–1、是否暂停。
#[derive(Clone, Copy, Default)]
pub struct Sounds<'a> {
    pub shapes: Option<&'a Shapes>,
    pub playing: Option<(&'a str, f32, bool)>,
}

/// 一张卡或一条音频此刻的声音状态。
#[derive(Clone, Copy, Default)]
pub struct Sound<'a> {
    pub shape: Option<&'a Shape>,
    pub at: Option<f32>,
    pub paused: bool,
}

impl<'a> Sounds<'a> {
    /// 这张卡的声音（不是录音、视频的卡全是空的）。
    pub fn of(&self, c: &Content) -> Sound<'a> {
        let Some(src) = c.media.as_deref() else { return Sound::default() };
        self.of_src(src)
    }

    /// 按库内音频相对路径查波形与播放状态（编辑页 / 聚焦看音频条共用）。
    pub fn of_src(&self, src: &str) -> Sound<'a> {
        let hit = self.playing.filter(|(p, _, _)| *p == src);
        Sound {
            shape: self.shapes.and_then(|m| m.get(src)),
            at: hit.map(|(_, at, _)| at),
            paused: hit.is_some_and(|(_, _, paused)| paused),
        }
    }
}

/// 把秒数格式化成 `03:12` 或 `1:03:12`。
pub fn format_time(secs: f32) -> String {
    let t = secs.max(0.0).round() as u64;
    let (h, m, sec) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{sec:02}") } else { format!("{m:02}:{sec:02}") }
}

/// 元信息一行：播放/暂停时显示 `当前 / 总长`，空闲时显示 `功能名 · 总长`。
fn meta(template: &str, kind: &str, i: &Info) -> String {
    let Some(sh) = i.sound.shape else { return kind.to_string() };
    if let Some(at) = i.sound.at {
        return format!("{} / {}", format_time(at.clamp(0.0, 1.0) * sh.secs), format_time(sh.secs));
    }
    template.replace("{kind}", kind).replace("{time}", &format_time(sh.secs))
}

/// 元信息那一行的高（像素）；不显示是 0。
fn meta_h(s: &NodeStyle, k: f32) -> f32 {
    if shown(&s.tag) { s.tag.line(k) } else { 0.0 }
}

/// 波形那一条的上沿（像素）：纸底减内边距、元信息行、一道槽间空、band。
fn top(b: &Geo, s: &NodeStyle) -> f32 {
    let mh = meta_h(s, b.k);
    b.rect[3] - b.pad - mh - if mh > 0.0 { slots::gap(b.pad) } else { 0.0 } - b.band
}

/// 音频卡左侧播放/暂停圆形按钮的屏幕矩形（仅当卡片有足够高度显示波形时返回 Some）。
pub fn play_rect(b: &Geo, s: &NodeStyle) -> Option<Rect> {
    if b.band < 1.0 || !shown(&s.tag) {
        return None;
    }
    let y0 = top(b, s);
    let x0 = b.rect[0] + b.pad;
    let d = b.band;
    if x0 + d * 2.0 >= b.rect[2] - b.pad {
        return None;
    }
    Some([x0, y0, x0 + d, y0 + d])
}

/// 音频卡可点击/拖动跳转进度的波形区域矩形。
pub fn bar_rect(b: &Geo, s: &NodeStyle) -> Option<Rect> {
    if b.band < 1.0 {
        return None;
    }
    let y0 = top(b, s);
    let x0 = match play_rect(b, s) {
        Some(pr) => pr[2] + slots::gap(b.pad),
        None => b.rect[0] + b.pad,
    };
    let x1 = b.rect[2] - b.pad;
    (x1 > x0).then_some([x0, y0, x1, y0 + b.band])
}

/// 波形的点：峰值一上一下交替画成一条线（画的线，不是填色的条），没有波形是两端一道平线。
fn points(x0: f32, x1: f32, mid: f32, half: f32, shape: Option<&Shape>) -> Vec<Point> {
    let peaks = shape.map_or(&[][..], |s| &s.peaks[..]);
    if peaks.len() < 2 {
        return vec![[x0, mid], [x1, mid]];
    }
    let n = peaks.len() - 1;
    peaks.iter().enumerate().map(|(i, p)| {
        let sign = if i % 2 == 0 { -1.0 } else { 1.0 };
        [x0 + (x1 - x0) * i as f32 / n as f32, mid + sign * p * half]
    }).collect()
}

/// 画一枚干净的播放（▶）或暂停（❚❚）圆钮，白板音频卡与卡片内音频条共用。
pub fn draw_play_button(p: &mut Painter, btn: Rect, playing: bool, accent: kb_theme::Rgba, fg: kb_theme::Rgba, bg: kb_theme::Rgba) {
    let r = (btn[2] - btn[0]).min(btn[3] - btn[1]) / 2.0;
    let cx = (btn[0] + btn[2]) / 2.0;
    let cy = (btn[1] + btn[3]) / 2.0;
    let fill_col = if playing { accent } else { fg };
    p.fill(&path::round_rect(btn[0], btn[1], btn[2], btn[3], r), fill_col, FillMode::Solid);
    let half = r / 2.0;
    if playing {
        // 暂停双竖条 ❚❚
        let bw = (half / 2.0).max(1.0);
        let gap = bw / 2.0;
        let top = cy - half;
        let bot = cy + half;
        p.fill(&path::rect([cx - gap - bw, top, cx - gap, bot], 0.0), bg, FillMode::Solid);
        p.fill(&path::rect([cx + gap, top, cx + gap + bw, bot], 0.0), bg, FillMode::Solid);
    } else {
        // 播放实心右三角 ▶（重心略右移半个像素视觉居中）
        let shift = half / 2.0 / 2.0;
        let tri = vec![
            [cx - half + shift, cy - half],
            [cx + half + shift, cy],
            [cx - half + shift, cy + half],
        ];
        p.fill(&polyline(&tri, true), bg, FillMode::Solid);
    }
}

impl Decoration for Wave {
    fn area(&self, a: Rect, b: &Geo, s: &NodeStyle, _: &Info) -> Rect {
        if b.band < 1.0 { a } else { [a[0], a[1], a[2], a[3].min(top(b, s) - slots::gap(b.pad))] }
    }
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, i: &Info) {
        if b.band < 1.0 || s.title.opacity <= 0.0 || i.text_alpha <= 0.0 {
            return;
        }
        let prev = p.opacity;
        p.opacity *= s.title.opacity * i.text_alpha;
        let active_playing = i.sound.at.is_some() && !i.sound.paused;
        if let Some(btn) = play_rect(b, s) {
            draw_play_button(p, btn, active_playing, s.accent, s.title.color, s.fill);
        }
        if let Some(bar) = bar_rect(b, s) {
            let (x0, x1) = (bar[0], bar[2]);
            let half = b.band / 2.0;
            let mid = bar[1] + half;
            let pts = points(x0, x1, mid, half, i.sound.shape);
            // 笔的种子是这张卡的实例 id（Painter::seed）；91 只是区分同一张卡上不同的笔（同 say.rs 的 90）。
            p.brush(&polyline(&pts, false), s.title.color, i.wave.pen * p.k, 91);
            if let Some(at) = i.sound.at {
                // 小点落在波形上：已播放前缀叠一层朱红，再画可拖动进度圆点。
                let x = x0 + (x1 - x0) * at.clamp(0.0, 1.0);
                let j = pts.windows(2).position(|w| x <= w[1][0]).unwrap_or(pts.len() - 2);
                let [a, c] = [pts[j], pts[j + 1]];
                let y = a[1] + (c[1] - a[1]) * ((x - a[0]) / (c[0] - a[0]).max(f32::EPSILON));
                let mut played: Vec<Point> = pts[..=j].to_vec();
                played.push([x, y]);
                p.brush(&polyline(&played, false), s.accent, i.wave.pen * p.k, 92);
                let r = i.wave.dot * b.k;
                p.fill(&path::round_rect(x - r, y - r, x + r, y + r, r), s.accent, FillMode::Solid);
            }
        }
        if shown(&s.tag) {
            let x0 = b.rect[0] + b.pad;
            let x1 = b.rect[2] - b.pad;
            let y = b.rect[3] - b.pad - s.tag.line(b.k);
            p.text(&meta(&i.wave.meta, i.kind, i), &s.tag, x0, y, x1 - x0, Align::Start, 1.0);
        }
        p.opacity = prev;
    }
}

