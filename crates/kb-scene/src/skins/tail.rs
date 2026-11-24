//! 对话气泡：主体往上让出 band，下边靠左伸出一个三角小尾巴。

use super::{Decoration, Geo};
use crate::{draw::Rect, path::Contour};

pub struct Tail;

fn on(b: &Geo) -> bool {
    b.band >= 1.0
}

impl Decoration for Tail {
    fn rect(&self, r: Rect, b: &Geo) -> Rect {
        if on(b) { [r[0], r[1], r[2], r[3] - b.band] } else { r }
    }
    fn bottom(&self, c: &mut Contour, b: &Geo) {
        if !on(b) {
            return;
        }
        let (x0, y) = (b.rect[0], b.rect[3]);
        let tx = x0 + b.w * 0.32;
        c.line(tx, y).line(x0 + b.w * 0.18, y + b.band).line(tx - b.band * 1.1, y);
    }
}
