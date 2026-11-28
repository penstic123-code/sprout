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

/// 界面交给白板的声音状态：探测好的表、正在放哪个文件放到哪（0–1）。
#[derive(Clone, Copy, Default)]
pub struct Sounds<'a> {
    pub shapes: Option<&'a Shapes>,
    pub playing: Option<(&'a str, f32)>,
}

/// 一张卡此刻的声音：它的波形（没探测好是 None）、正在放就是放到哪。
#[derive(Clone, Copy, Default)]
pub struct Sound<'a> {
    pub shape: Option<&'a Shape>,
    pub at: Option<f32>,
}

impl<'a> Sounds<'a> {
    /// 这张卡的声音（不是录音、视频的卡全是空的）。
    pub fn of(&self, c: &Content) -> Sound<'a> {
        let Some(src) = c.media.as_deref() else { return Sound::default() };
        Sound { shape: self.shapes.and_then(|m| m.get(src)), at: self.playing.filter(|(p, _)| *p == src).map(|(_, at)| at) }
    }
}

/// 元信息一行：功能名；探测到时长按主题 [wave] meta 的模板（{kind} 功能名、{time} 时长 03:12，满一小时 1:03:12）。
fn meta(template: &str, kind: &str, s: Option<&Shape>) -> String {
    let Some(sh) = s else { return kind.to_string() };
    let t = sh.secs.round() as u64;
    let (h, m, sec) = (t / 3600, t / 60 % 60, t % 60);
    let time = if h > 0 { format!("{h}:{m:02}:{sec:02}") } else { format!("{m:02}:{sec:02}") };
    template.replace("{kind}", kind).replace("{time}", &time)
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
        let (x0, x1) = (b.rect[0] + b.pad, b.rect[2] - b.pad);
        let half = b.band / 2.0;
        let mid = top(b, s) + half;
        let pts = points(x0, x1, mid, half, i.sound.shape);
        // 笔的种子是这张卡的实例 id（Painter::seed）；91 只是区分同一张卡上不同的笔（同 say.rs 的 90）。
        p.brush(&polyline(&pts, false), s.title.color, i.wave.pen * p.k, 91);
        if let Some(at) = i.sound.at {
            // 小点落在波形上：在相邻两点之间按横坐标插值。
            let x = x0 + (x1 - x0) * at.clamp(0.0, 1.0);
            let j = pts.windows(2).position(|w| x <= w[1][0]).unwrap_or(pts.len() - 2);
            let [a, c] = [pts[j], pts[j + 1]];
            let y = a[1] + (c[1] - a[1]) * ((x - a[0]) / (c[0] - a[0]).max(f32::EPSILON));
            let r = i.wave.dot * b.k;
            p.fill(&path::round_rect(x - r, y - r, x + r, y + r, r), s.accent, FillMode::Solid);
        }
        if shown(&s.tag) {
            let y = b.rect[3] - b.pad - s.tag.line(b.k);
            p.text(&meta(&i.wave.meta, i.kind, i.sound.shape),&s.tag, x0, y, x1 - x0, Align::Start, 1.0);
        }
        p.opacity = prev;
    }
}

