//! 皮肤的装饰图元（plan.md 5.2a）：一种装饰一个文件。皮肤本身是主题数据，
//! 只有出现一种新装饰时才在这里加文件，并在 kb_theme::Deco 里加一项。

pub mod tape;

use kb_theme::{Deco, NodeStyle};

use crate::draw::{Color, Prim, Rect};

/// 画一个装饰。r 是节点在屏幕上的矩形，k 是尺寸单位到屏幕像素的倍数，fade 乘上整体透明度。
pub fn paint(out: &mut Vec<Prim>, deco: Deco, style: &NodeStyle, r: Rect, k: f32, fade: &dyn Fn(Color) -> Color) {
    match deco {
        Deco::Tape => tape::paint(out, &style.tape, r, k, fade),
    }
}
