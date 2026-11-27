//! 编辑页上的笔迹（design/editor.md「在页上画」）：挂点在屏幕哪儿由调用方按块的排版算好（kb-app page_ink.rs），
//! 这里只把每条笔迹从它的挂点画出来——点是相对挂点的页面单位，画法和白板同一份（ink/paint.rs `stroke`）。
//! 压在下面的画笔（荧光笔、水彩）先画；裁在纸里。

use kb_domain::{Id, Stroke};
use kb_theme::Theme;

use crate::{draw::{Prim, Rect}, ink::paint, sheet, ui::Sketch, viewport::Viewport};

/// 一条要画的笔迹：挂点此刻的屏幕位置、整体透明度（找不到块的变淡、橡皮擦擦过的变淡）。
pub struct Placed<'a> {
    pub stroke: &'a Stroke,
    pub origin: [f32; 2],
    pub fade: f32,
}

/// paper：纸此刻的矩形（裁在里面）；alpha：纸上内容的透明度；live：正在画的一笔和它的点相对的屏幕原点；win：窗口大小。
#[allow(clippy::too_many_arguments)]
pub fn paint(out: &mut Vec<Prim>, theme: &Theme, paper: Rect, alpha: f32, strokes: &[Placed], live: Option<(&Sketch, [f32; 2])>, d: f32, win: [f32; 2]) {
    let face = theme.ui_style("page_paper", &[]);
    let radius = sheet::radius(&face, d, paper);
    out.push(Prim::Clip { rect: paper, radius, corner: sheet::corner(face.corner, radius, paper, theme.lod.corner * d) });
    let view = |o: [f32; 2]| Viewport { pan: [o[0] as f64, o[1] as f64], zoom: 1.0, dpr: d as f64, size: [win[0] as f64, win[1] as f64] };
    placed(out, theme, strokes, 1.0, d, alpha);
    if let Some((sk, o)) = live.filter(|(sk, _)| sk.points.len() > 1) {
        let mut s = Stroke::new(Id(0), Id(0), &sk.brush, sk.points.clone());
        (s.color, s.size, s.alpha) = (sk.color.clone(), sk.size, sk.alpha);
        paint::stroke(out, &s, &s.points, theme, &view(o), 1.0, alpha, None);
    }
    out.push(Prim::Unclip);
}

/// 按挂点画一批笔迹，压在下面的画笔先画；zoom：一个页面单位画成多少逻辑像素（编辑页上是 1，白板卡上按卡宽缩，card_ink.rs）。
/// 线宽跟着 zoom 缩，最细不过 [stroke] thin（ink/paint.rs 同一条）。调用方负责裁剪。画一条笔迹只用视口的平移和缩放，不读屏幕尺寸。
pub fn placed(out: &mut Vec<Prim>, theme: &Theme, strokes: &[Placed], zoom: f32, d: f32, alpha: f32) {
    let view = |o: [f32; 2]| Viewport { pan: [o[0] as f64, o[1] as f64], zoom: zoom as f64, dpr: d as f64, size: [0.0; 2] };
    let under = |s: &Stroke| s.deco.is_none() && paint::brush(theme, &s.tool).under;
    for low in [true, false] {
        for p in strokes.iter().filter(|p| under(p.stroke) == low) {
            paint::stroke(out, p.stroke, &p.stroke.points, theme, &view(p.origin), 1.0, p.fade * alpha, None);
        }
    }
}
