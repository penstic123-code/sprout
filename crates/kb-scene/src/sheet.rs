//! 一张纸（visual-language.md「材质」）：从下到上环境影、接触影、厚度、纸色、扫描纸纹、纸外缘。
//! 卡片（node.rs）、远看的纸形（board.rs）、收起的纸叠（frame.rs）都从这一处画，取卡片级的同一组主题值——
//! 远近只换纸的大小，不换语言。只画纸，不画纸上的东西。
//! 尺寸单位是画笔的 k（一个样式单位多少屏幕像素）：影子、圆角、纸边宽、纸纹都按它。

use kb_theme::{FillMode, NodeStyle, Rgba, ShadowStyle};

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

/// 在 rect（屏幕像素）画一张纸：材质取样式 s，纸色 fill 单给（调色盘的纸色块）；
/// grain = false 不铺纸纹（远看的纸形：看不出，省一层贴图）。
/// 平涂、实线纸边时直接出矩形图元（Pen::border 对干净的笔也是），不走路径采样：远看一屏几十上百张纸，每帧不为它们分配。
pub fn paint(p: &mut Painter, rect: Rect, s: &NodeStyle, fill: Rgba, grain: bool) {
    let (k, o) = (p.k, p.opacity);
    let fade = |c: Rgba| [c.0[0], c.0[1], c.0[2], c.0[3] * o];
    let r = radius(s, k, rect);
    let [x0, y0, x1, y1] = rect;
    // 环境影在下、接触影在上：纸贴着桌面，不浮。厚度是同一张纸往正下方平移、不模糊的一层，
    // 被纸盖住后只露出下沿一条切口（左右上都不露），所以和影子同一个画法。
    for sh in [&s.shadow2, &s.shadow, &s.thick] {
        under(p.out, rect, r, sh, k, fade(sh.color));
    }
    if s.fill_mode == FillMode::Solid {
        p.out.push(Prim::Fill { rect, radius: r, color: fade(fill) });
    } else {
        p.fill(&path::round_rect(x0, y0, x1, y1, r), fill, s.fill_mode);
    }
    // 纸纹压在底色上、内容下：纸本身的纤维和明暗不匀，字和画都在它上面。
    if grain {
        p.grain(&path::round_rect(x0, y0, x1, y1, r), s.grain, s.grain_size, s.grain_max);
    }
    if s.edge.width > 0.0 {
        if s.edge.dash.is_solid() {
            Pen { pencil: p.pencil, color: fade(s.edge.color), width: s.edge.width * k, dpr: p.dpr, seed: p.seed }.border(p.out, rect, r, k, false);
        } else {
            p.line(&path::round_rect(x0, y0, x1, y1, r), s.edge.color, s.edge.width * k, s.edge.dash.0, 0);
        }
    }
}

/// 纸下面的一层（影子或厚度）：纸的矩形往外扩 spread、往下移 dy，再模糊 blur（都乘 k，屏幕像素）。
/// 远看省掉看不见的：偏移和模糊都不到半个像素的层不出；模糊不到半个像素的出实心矩形（厚度本来就不模糊）。
/// 这不是另设的门槛，只是不画屏幕上分辨不出的东西（远看一屏上百张纸，每张少两层模糊）。
fn under(out: &mut Vec<Prim>, rect: Rect, r: f32, sh: &ShadowStyle, k: f32, color: [f32; 4]) {
    let (dy, blur, grow) = (sh.dy * k, sh.blur * k, sh.spread * k);
    if color[3] <= 0.0 || (dy < 0.5 && blur < 0.5) {
        return;
    }
    let rect = [rect[0] - grow, rect[1] - grow + dy, rect[2] + grow, rect[3] + grow + dy];
    let radius = (r + grow).max(0.0);
    out.push(if blur < 0.5 { Prim::Fill { rect, radius, color } } else { Prim::Shadow { rect, radius, blur, color } });
}
