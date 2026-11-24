//! 票根：右边一段 band 宽的存根，上下各一个半圆缺口，中间一条打孔虚线。存根里写功能名和数量。

use std::f32::consts::PI;

use kb_theme::{NodeStyle, Part, TextStyle};

use super::{Decoration, Geo, Info};
use crate::{
    draw::{Align, Rect},
    painter::Painter,
    path::{Contour, polyline},
};

pub struct Perforation;

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}
fn at(b: &Geo) -> f32 {
    b.rect[2] - b.band
}
fn notch(b: &Geo) -> f32 {
    (b.band * 0.14).min((b.rect[3] - b.rect[1]) * 0.12)
}

impl Decoration for Perforation {
    fn claims(&self, b: &Geo) -> &'static [Part] {
        if on(b) { &[Part::Tag, Part::Count] } else { &[] }
    }
    fn top(&self, c: &mut Contour, b: &Geo) {
        if on(b) {
            c.line(at(b) - notch(b), b.rect[1]).arc(at(b), b.rect[1], notch(b), PI, 0.0);
        }
    }
    fn bottom(&self, c: &mut Contour, b: &Geo) {
        if on(b) {
            c.line(at(b) + notch(b), b.rect[3]).arc(at(b), b.rect[3], notch(b), 0.0, -PI);
        }
    }
    fn area(&self, a: Rect, b: &Geo) -> Rect {
        if on(b) { [a[0], a[1], at(b) - notch(b), a[3]] } else { a }
    }
    fn inside(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, c: &Info) {
        if !on(b) {
            return;
        }
        let (x, r) = (at(b), notch(b));
        // 打孔虚线的节距跟线宽走。
        let dash = s.stroke.width * 2.5;
        p.line(&polyline(&[[x, b.rect[1] + r * 1.6], [x, b.rect[3] - r * 1.6]], false), s.stroke.color, s.stroke.width * b.k * 0.8, [dash, dash], 85);
        let lh = s.tag.size * s.tag.line_height * b.k;
        let cy = (b.rect[1] + b.rect[3]) / 2.0;
        let w = b.band - b.pad * 0.6;
        p.text(c.kind_name, &s.tag, x + b.band / 2.0, cy - lh, w, Align::Center, 1.0);
        let count = if c.content.count.is_empty() { "No.1" } else { &c.content.count };
        p.text(count, &TextStyle { color: s.body.color, ..s.tag }, x + b.band / 2.0, cy, w, Align::Center, 1.0);
    }
}
