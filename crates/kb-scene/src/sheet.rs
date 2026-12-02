//! 一个凸起或凹下的面（ui-redesign.md「材质系统」、restyle-v3.md 第 2 节）：从下到上环境影、接触影、面、棱；
//! 凹下的面是槽底、底沿一线亮、上沿内影。白板的卡片（node.rs）、远看的纸形（board.rs）、收起的纸叠（frame.rs）、
//! 编辑页的纸，和 kb-ui 的控件底（paint.rs draw_box）都从这一处画——远近、白板和界面只换大小，不换语言。
//! 只画面，不画面上的东西。尺寸单位是 k（一个样式单位多少屏幕像素）：影子、圆角、棱宽都按它。
//! 都用实心圆角矩形和解析式的模糊矩形拼，除了凹槽的一次裁剪不用离屏层，也不用模糊滤镜（restyle-v3.md 第 2 节）。
//! 面的角是连续曲率角（超椭圆，`draw::corner_path`，2.10）：面、棱三层、槽的裁剪、满版照片拿同一个 k；落影仍是解析式的圆角矩形（影是糊的，角形看不出）。

use std::sync::Arc;

use kb_theme::{BevelStyle, FillMode, NodeStyle, Rgba, ShadowStyle, WellStyle};

use crate::{
    draw::{Color, Prim, Rect},
    painter::Painter,
    path,
    pencil::Pen,
    surface,
};

/// 面的圆角（屏幕像素）：样式圆角乘 k，不超过短边一半（再大就成了胶囊）。装饰排版也用它。
pub fn radius(s: &NodeStyle, k: f32, rect: Rect) -> f32 {
    (s.radius * k).min((rect[2] - rect[0]) / 2.0).min((rect[3] - rect[1]) / 2.0).max(0.0)
}

/// 这块面实际用哪种角：样式的 k（1 = 圆弧）；屏上圆角小于 min（[lod] corner × dpr）、或已经是胶囊 / 圆（圆角到了短边一半）
/// 时退回圆弧 1——前者差别落不满一个像素，后者主人定了胶囊和圆仍是正圆（restyle-v3.md「定稿后补答」）。
pub fn corner(k: f32, r: f32, rect: Rect, min: f32) -> f32 {
    let half = (rect[2] - rect[0]).min(rect[3] - rect[1]) / 2.0;
    if r < min || r >= half - 0.5 { 1.0 } else { k.max(1.0) }
}

/// 在 rect（屏幕像素）画一个面：材质取样式 s，面色 fill 单给（调色盘的纸色块、背卡的 fill2）。
/// 平涂时直接出矩形图元，不走路径采样：远看一屏几十上百张纸，每帧不为它们分配。
/// 底色全透明就是没有面（自由文字的皮肤 bare）：影子、棱、纸边都不画，字直接写在桌面上。
pub fn paint(p: &mut Painter, rect: Rect, s: &NodeStyle, fill: Rgba) {
    paint_at(p, rect, s, fill, [s.padding * p.k; 2]);
}

/// 同 `paint`，纹样（横线、方格、点阵）的相位从离面左上角 origin（屏幕像素）处量起：整页的纸里字会滚、纸不动，相位随滚动量走。
pub fn paint_at(p: &mut Painter, rect: Rect, s: &NodeStyle, fill: Rgba, origin: [f32; 2]) {
    if fill.0[3] <= 0.0 {
        return;
    }
    let (k, o) = (p.k, p.opacity);
    let r = radius(s, k, rect);
    let c = corner(s.corner, r, rect, p.corner_min);
    // 环境影在下、接触影在上：两层一起读作这张纸离桌面多高（[elev.*] 成对给）。
    for sh in [&s.shadow2, &s.shadow] {
        under(p.out, rect, r, sh, k, sh.color.alpha(o));
    }
    if s.fill_mode == FillMode::Solid {
        face(p.out, rect, [r, c], fill, &s.bevel, &s.well, k, o);
        // 卡面纹样（方格纸、横线纸……）：间距是这张卡一行正文的行高，从内容区左上角量起，字号档一换线跟着走（surface.rs）。
        let ruler = surface::Ruler { unit: s.body.line(k), origin };
        surface::paint(p.out, rect, [r, c], &s.surface, ruler, p.dpr, o);
    } else {
        let [x0, y0, x1, y1] = rect;
        p.fill(&path::round_rect(x0, y0, x1, y1, r), fill, s.fill_mode);
    }
    if s.edge.width > 0.0 {
        Pen { pencil: p.pencil, color: s.edge.color.alpha(o), width: s.edge.width * k, dpr: p.dpr, seed: p.seed }.border(p.out, rect, r, k, false, s.edge.dash.0);
    }
}

/// 面本身（不含落影）：平涂的面色，有棱就叠出棱，有凹槽就画槽。kb-ui 的控件底也调它（和白板同一个画法）。
/// shape 是 [圆角, 角形 k]（屏幕像素；k 由 `corner` 定好），o 是整体透明度。
///
/// 棱（restyle-v3.md 2.2）是三块同圆角的实心矩形，不裁剪也不描边：整块底沿色 → 往上收 width 的一块顶沿色 →
/// 上下各收 width 的一块面色。底沿、顶沿色先按透明度叠在面色上算成不透明色，三块叠起来才不透出下面那块。
/// 棱宽不到半个屏幕像素（远看）只画面色那一块：画了也分辨不出，一万张卡远看时每张省两个填充。
///
/// 凹槽（2.3）用同样的收边法画底沿一线亮，再在槽里裁一块、把一个模糊矩形放在槽顶外面，它的模糊尾巴漏进槽里就是内上影。
/// 浅槽（2.10）：槽外的亮线 lip 是往下挪 width 的一块、垫在面底下（只露出底下那一线）；内影多一层 shadow2。
#[allow(clippy::too_many_arguments)]
pub fn face(out: &mut Vec<Prim>, rect: Rect, [r, c]: [f32; 2], fill: Rgba, bevel: &BevelStyle, well: &WellStyle, k: f32, o: f32) {
    let [x0, y0, x1, y1] = rect;
    let (bw, ww) = (bevel.width * k, well.width * k);
    let raised = bw >= 0.5 && (bevel.top.0[3] > 0.0 || bevel.bottom.0[3] > 0.0) && y1 - y0 > bw * 2.0;
    let sunk = ww >= 0.5 && well.bottom.0[3] > 0.0 && y1 - y0 > ww;
    let mut fill_at = |rect: Rect, color: Color| out.push(Prim::Fill { rect, radius: r, corner: c, color });
    if ww >= 0.5 && well.lip.0[3] > 0.0 {
        fill_at([x0, y0 + ww, x1, y1 + ww], well.lip.alpha(o));
    }
    if raised {
        fill_at(rect, over(bevel.bottom, fill).alpha(o));
        fill_at([x0, y0, x1, y1 - bw], over(bevel.top, fill).alpha(o));
        fill_at([x0, y0 + bw, x1, y1 - bw], fill.alpha(o));
    } else if sunk {
        fill_at(rect, over(well.bottom, fill).alpha(o));
        fill_at([x0, y0, x1, y1 - ww], fill.alpha(o));
    } else {
        fill_at(rect, fill.alpha(o));
    }
    for sh in [&well.shadow, &well.shadow2] {
        inner_shadow(out, rect, [r, c], sh, k, sh.color.alpha(o));
    }
}

/// 槽里的内上影：裁到槽里，模糊矩形的下沿压在槽顶往下 dy 处、左右和上面都伸出槽外一个模糊半径以上，
/// 只有往下的那条模糊尾巴落进槽里。偏移和模糊都不到半像素就不画（同 under）。
fn inner_shadow(out: &mut Vec<Prim>, rect: Rect, [r, c]: [f32; 2], sh: &ShadowStyle, k: f32, color: Color) {
    let (dy, blur) = (sh.dy * k, sh.blur * k);
    if color[3] <= 0.0 || (dy < 0.5 && blur < 0.5) {
        return;
    }
    let [x0, y0, x1, _] = rect;
    let reach = blur * 2.0 + r;
    out.push(Prim::Clip { rect, radius: r, corner: c });
    out.push(Prim::Shadow { rect: [x0 - reach, y0 - reach * 2.0, x1 + reach, y0 + dy], radius: 0.0, blur, color });
    out.push(Prim::Unclip);
}

/// 满版照片（restyle-v3.md 2.4）：图铺满 rect、裁到同一个圆角里（多出的居中裁掉）。图位的底色由调用方先铺。
/// shape 是 [圆角, 角形 k]，同 face。
pub fn photo(out: &mut Vec<Prim>, rect: Rect, [r, c]: [f32; 2], src: &Arc<str>, o: f32) {
    if o <= 0.0 {
        return;
    }
    out.push(Prim::Clip { rect, radius: r, corner: c });
    out.push(Prim::Image { rect, src: src.clone(), alpha: o });
    out.push(Prim::Unclip);
}

/// 面下面的一层落影：面的矩形往外扩 spread、往下移 dy，再模糊 blur（都乘 k，屏幕像素）。
/// 远看省掉看不见的：偏移和模糊都不到半个像素的层不出；模糊不到半个像素的出实心矩形。
/// 这不是另设的门槛，只是不画屏幕上分辨不出的东西（远看一屏上百张纸，每张少两层模糊）。
pub fn under(out: &mut Vec<Prim>, rect: Rect, r: f32, sh: &ShadowStyle, k: f32, color: Color) {
    let (dy, blur, grow) = (sh.dy * k, sh.blur * k, sh.spread * k);
    if color[3] <= 0.0 || (dy < 0.5 && blur < 0.5) {
        return;
    }
    let rect = [rect[0] - grow, rect[1] - grow + dy, rect[2] + grow, rect[3] + grow + dy];
    let radius = (r + grow).max(0.0);
    out.push(if blur < 0.5 { Prim::Fill { rect, radius, corner: 1.0, color } } else { Prim::Shadow { rect, radius, blur, color } });
}

/// top 按自己的透明度叠在 base 上（sRGB 里的普通"盖上去"，和 CSS 的 inset 阴影叠在背景上一样），透明度取 base 的。
fn over(top: Rgba, base: Rgba) -> Rgba {
    let a = top.0[3];
    let c = |i: usize| top.0[i] * a + base.0[i] * (1.0 - a);
    Rgba([c(0), c(1), c(2), base.0[3]])
}
