//! 一张纸（visual-language.md「纸卡片」共同规则）：环境影、接触影、纸色、扫描纸纹、纸边。
//! 卡片（node.rs）、远看的纸形（board.rs）、收起的纸叠（frame.rs）都从这一处画，取卡片级的同一组主题值——
//! 远近只换纸的大小，不换语言。只画纸，不画纸上的东西。
//! 尺寸单位是画笔的 k（一个样式单位多少屏幕像素）：影子、圆角、纸边宽、纸纹都按它。

use kb_theme::{FillMode, NodeStyle, Rgba};

use crate::{
    draw::{Prim, Rect},
    painter::Painter,
    path,
    pencil::Pen,
};

/// 纸的圆角（屏幕像素）：样式圆角乘 k，不超过短边一半（再大就成了胶囊）。装饰排版也用它。
pub fn radius(s: &NodeStyle, k: f32, rect: Rect) -> f32 {
    (s.radius * k).min((rect[2] - rect[0]) / 2.0).min((rect[3] - rect[1]) / 2.0).max(0.0)
}

/// 这张纸歪几度（弧度）：按 id 散在 ±tilt 之间（九档），缩放拖动时不变；张张一样歪反而像排过版。
/// 先乘一个奇数再取高位，相邻 id 也能落到不同档。
pub fn turn(seed: u64, tilt: f32) -> f32 {
    let step = (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 60) % 9;
    (tilt * (step as f32 / 4.0 - 1.0)).to_radians()
}

/// 在 rect（屏幕像素）画一张纸：材质取样式 s，纸色 fill 单给（纸叠后面几张是第二种纸）；
/// misregister 是套色错位（只给卡片的底色）；grain = false 不铺纸纹（远看的纸形：看不出，省一层贴图）。
/// 平涂、实线纸边时直接出矩形图元（Pen::border 对干净的笔也是），不走路径采样：远看一屏几十上百张纸，每帧不为它们分配。
pub fn paint(p: &mut Painter, rect: Rect, s: &NodeStyle, fill: Rgba, misregister: [f32; 2], grain: bool) {
    let (k, o) = (p.k, p.opacity);
    let fade = |c: Rgba| [c.0[0], c.0[1], c.0[2], c.0[3] * o];
    let r = radius(s, k, rect);
    let [x0, y0, x1, y1] = rect;
    // 环境影在下、接触影在上：纸贴着桌面，不浮。
    for sh in [&s.shadow2, &s.shadow].into_iter().filter(|sh| sh.color.0[3] > 0.0) {
        let dy = sh.dy * k;
        p.out.push(Prim::Shadow { rect: [x0, y0 + dy, x1, y1 + dy], radius: r, blur: sh.blur * k, color: fade(sh.color) });
    }
    if s.fill_mode == FillMode::Solid && misregister == [0.0, 0.0] {
        p.out.push(Prim::Fill { rect, radius: r, color: fade(fill) });
    } else {
        p.fill(&path::round_rect(x0, y0, x1, y1, r), fill, s.fill_mode, misregister);
    }
    // 纸纹压在底色上、内容下：纸本身的纤维和明暗不匀，字和画都在它上面。
    if grain {
        p.grain(&path::round_rect(x0, y0, x1, y1, r), s.grain, s.grain_max);
    }
    if s.edge.width > 0.0 {
        if s.edge.dash.is_solid() {
            Pen { pencil: p.pencil, color: fade(s.edge.color), width: s.edge.width * k, dpr: p.dpr, seed: p.seed }.border(p.out, rect, r, k, false);
        } else {
            p.line(&path::round_rect(x0, y0, x1, y1, r), s.edge.color, s.edge.width * k, s.edge.dash.0, 0);
        }
    }
}
