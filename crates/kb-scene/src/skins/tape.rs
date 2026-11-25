//! 胶带：半透明的一截，两端撕成锯齿，横跨上边中间，按卡片 id 定一个小角度（-5° 到 1°）；
//! 样式 tape.stripe 有颜色时加几道斜纹（和纸胶带）。每种皮肤都带着它，颜色透明就是没有（样式字段 tape）。
//! 和 lab/sketch/draw.js 的 tape 对应。界面上的框（聊天里的白板预览）也用同一截胶带（kb-ui 的 draw_box 调 strip）。

use kb_theme::{FillMode, NodeStyle, Rgba, TapeStyle};

use super::{Decoration, Geo, Info};
use crate::{
    draw::{Point, Rect},
    painter::Painter,
    path::polyline,
};

pub struct Tape;

/// 撕口的深度、斜纹的间距 / 宽 / 倾斜，都是尺寸单位。
const TEAR: f32 = 2.5;
const STRIPE_GAP: f32 = 9.0;
const STRIPE_W: f32 = 2.4;
const STRIPE_LEAN: f32 = 6.0;
/// 斜纹比胶带淡多少。
const STRIPE_ALPHA: f32 = 0.55;

impl Decoration for Tape {
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, _: &Info) {
        strip(p, b.rect, &s.tape, b.k);
    }
}

/// 一截胶带贴在 rect 上边中间；k 是一个尺寸单位的像素数。颜色透明就不画。
pub fn strip(p: &mut Painter, rect: Rect, tape: &TapeStyle, k: f32) {
    if tape.color.0[3] <= 0.01 {
        return;
    }
    let (tw, th) = (tape.size[0] * k / 2.0, tape.size[1] * k / 2.0);
    let at = [(rect[0] + rect[2]) / 2.0, rect[1] + 2.0 * k];
    let angle = (-5.0 + (p.seed % 3) as f32 * 3.0).to_radians();
    let (sin, cos) = angle.sin_cos();
    let place = |x: f32, y: f32| -> Point { [at[0] + x * cos - y * sin, at[1] + x * sin + y * cos] };
    // 左端从上往下、右端从下往上，奇数点往外凸出去一点：撕口。
    let side = |x: f32, dir: f32| (0..5).map(move |i| (x + if i % 2 == 1 { dir * TEAR * k } else { 0.0 }, -th + i as f32 * th / 2.0));
    let ring: Vec<Point> = side(-tw, -1.0).chain(side(tw, 1.0).collect::<Vec<_>>().into_iter().rev()).map(|(x, y)| place(x, y)).collect();
    p.fill(&polyline(&ring, true), tape.color, FillMode::Solid, [0.0, 0.0]);
    if tape.stripe.0[3] <= 0.01 {
        return;
    }
    let [r, g, bl, a] = tape.stripe.0;
    let stripe = Rgba([r, g, bl, a * STRIPE_ALPHA]);
    let (hw, lean) = (STRIPE_W * k / 2.0, STRIPE_LEAN * k);
    let mut x = -tw + 6.0 * k;
    while x < tw - 4.0 * k {
        let quad = [place(x - hw, th), place(x + hw, th), place(x + lean + hw, -th), place(x + lean - hw, -th)];
        p.fill(&polyline(&quad, true), stripe, FillMode::Solid, [0.0, 0.0]);
        x += STRIPE_GAP * k;
    }
}
