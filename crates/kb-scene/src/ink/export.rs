//! 笔迹存为图片（design/ink.md「存为图片」）：只把选中的几条笔迹画成一份透明底的绘制清单，大小贴着笔迹的外框。
//! 画法就是白板上那一条（`paint::stroke`），只换了一个视口：同样的缩放和 dpr 再乘 `[stroke] export_scale`，
//! 所以屏幕像素计的东西（抖动、颗粒、细线下限）也跟着放大，成图就是白板上那一眼的放大，不是另一种画法。

use kb_domain::Stroke;
use kb_theme::Theme;

use crate::{
    draw::{DrawList, Prim},
    ink::paint,
    viewport::Viewport,
};

/// 一条笔迹此刻在当前空间里的样子：点（跟着卡的已按卡现在的位置摆好）和它所在空间一个单位在当前空间多大。
pub struct Placed<'a> {
    pub stroke: &'a Stroke,
    pub pts: Vec<[f64; 3]>,
    pub k: f64,
}

/// 一条笔迹占的外框（当前空间坐标，并进 out）：控制点的外框，再按它画出来会超出多少外扩：笔宽、箭头头、手写字、贴纸的整块底。
/// pts 是它此刻摆好的点，k 是它所在空间一个单位在当前空间多大。选中框（`Layer::frame` 顺手量）和存为图片共用。
pub fn reach(s: &Stroke, pts: &[[f64; 3]], k: f64, theme: &Theme, out: &mut [f64; 4]) {
    let mut take = |x: f64, y: f64, m: f64| {
        *out = [out[0].min(x - m), out[1].min(y - m), out[2].max(x + m), out[3].max(y + m)];
    };
    if let (Some(d), [a, b, ..]) = (s.deco.as_deref().and_then(|n| theme.deco.get(n)), pts) {
        // 贴纸：横轴 a→b，竖向各半个 aspect·长度；四个角都算进去（斜着放时外框比两个端点大）。
        let v = [a[1] - b[1], b[0] - a[0]];
        let h = f64::from(d.aspect) / 2.0;
        for (o, sign) in [(a, 1.0), (a, -1.0), (b, 1.0), (b, -1.0)] {
            take(o[0] + v[0] * h * sign, o[1] + v[1] * h * sign, 0.0);
        }
        return;
    }
    let width = f64::from(paint::brush(theme, &s.tool).width * s.size.unwrap_or(1.0));
    for q in pts {
        take(q[0], q[1], width * k);
    }
    let Some(end) = pts.last() else { return };
    if s.arrow {
        take(end[0], end[1], f64::from(theme.stroke.arrow) * width.sqrt() * k);
    }
    if let Some(t) = s.label.as_deref().filter(|t| !t.is_empty()) {
        // 手写字：起点在末端旁边，宽取字数乘字号（不超过最宽），高按最多三行。
        let size = f64::from(theme.stroke.label) * k;
        let at = theme.stroke.label_at.map(|v| f64::from(v) * size);
        let w = (t.chars().count() as f64 * size).min(f64::from(theme.stroke.label_width) * size);
        let h = f64::from(theme.stroke.label_lines.round()) * size * f64::from(theme.stroke.label_line_height);
        take(end[0] + at[0] + w / 2.0, end[1] + at[1] + h / 2.0, w.max(h) / 2.0);
    }
}

/// 一组笔迹合起来占的外框（当前空间坐标）；没有笔迹是 None。
pub fn bounds(placed: &[Placed], theme: &Theme) -> Option<[f64; 4]> {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    placed.iter().for_each(|p| reach(p.stroke, &p.pts, p.k, theme, &mut b));
    (b[0] <= b[2]).then_some(b)
}

/// 选中的笔迹 → 透明底的绘制清单和图的像素大小。`view` 是白板此刻的视口（缩放、dpr 取它）。
/// 一边超过 `[stroke] export_max` 就按比例缩小放大倍数。
pub fn list(placed: &[Placed], theme: &Theme, view: &Viewport) -> Option<(DrawList, [u32; 2])> {
    let b = bounds(placed, theme)?;
    let st = &theme.stroke;
    let ink = |scale: f64| Viewport { pan: [0.0; 2], zoom: view.zoom, dpr: view.dpr * scale, size: [0.0; 2] };
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    let extent = |scale: f64| {
        let vw = ink(scale);
        let pad = f64::from(st.export_pad) * vw.dpr;
        (w * vw.scale() + 2.0 * pad, h * vw.scale() + 2.0 * pad, pad)
    };
    let mut scale = f64::from(st.export_scale);
    let (ew, eh, _) = extent(scale);
    // 成图一边的上限；dpr 随放大倍数一起变，所以按"目前最长边 / 上限"整体缩小倍数再量一遍。
    let over = ew.max(eh) / f64::from(st.export_max);
    if over > 1.0 {
        scale /= over;
    }
    let (ew, eh, pad) = extent(scale);
    // 向下取整：向上取整会让最长边多出 1 像素，超过上限（GPU 纹理上限）。
    let size = [ew.floor().max(1.0) as u32, eh.floor().max(1.0) as u32];
    let mut vw = ink(scale);
    vw.size = [f64::from(size[0]), f64::from(size[1])];
    vw.pan = [pad - b[0] * vw.scale(), pad - b[1] * vw.scale()];
    let mut items: Vec<Prim> = Vec::new();
    // 压在下面的画笔（荧光笔、水彩）先画，同白板上的顺序。深色材质上的粉笔白不带出来：透明底上就是笔迹自己的颜色。
    for low in [true, false] {
        for p in placed.iter().filter(|p| (p.stroke.deco.is_none() && paint::brush(theme, &p.stroke.tool).under) == low) {
            paint::stroke(&mut items, p.stroke, &p.pts, theme, &vw, p.k, 1.0, None);
        }
    }
    Some((DrawList { background: [0.0; 4], items }, size))
}

#[cfg(test)]
mod tests {
    use kb_domain::Id;

    use super::*;

    fn pen(id: u128, pts: &[[f64; 2]]) -> Stroke {
        Stroke::new(Id(id), Id(1), "pen", pts.iter().map(|p| [p[0], p[1], 1.0]).collect())
    }

    fn placed(s: &Stroke) -> Placed<'_> {
        Placed { stroke: s, pts: s.points.clone(), k: 1.0 }
    }

    #[test]
    fn size_follows_bounds_scale_and_pad() {
        let theme = kb_theme::load(&[]).unwrap();
        let s = pen(1, &[[10.0, 10.0], [110.0, 10.0], [110.0, 60.0]]);
        let view = Viewport { pan: [0.0; 2], zoom: 1.0, dpr: 1.0, size: [800.0, 600.0] };
        let (list, size) = list(&[placed(&s)], &theme, &view).unwrap();
        assert_eq!(list.background[3], 0.0, "透明底");
        assert!(!list.items.is_empty());
        let (st, w) = (&theme.stroke, f64::from(theme.brush["pen"].width));
        // 外框 = 控制点外框 + 笔宽外扩，再乘放大倍数、加两边透明边。
        let want = |extent: f64| ((extent + 2.0 * w) * f64::from(st.export_scale) + 2.0 * f64::from(st.export_pad) * f64::from(st.export_scale)).floor() as u32;
        assert_eq!(size, [want(100.0), want(50.0)]);
        // 视口缩放、dpr 都按白板上当时的来：放大一倍的白板得到大一倍的图。
        let big = list_size(&s, &theme, Viewport { zoom: 2.0, ..view });
        assert!(big[0] > size[0] * 3 / 2);
    }

    fn list_size(s: &Stroke, theme: &Theme, view: Viewport) -> [u32; 2] {
        list(&[placed(s)], theme, &view).unwrap().1
    }

    #[test]
    fn huge_selection_is_scaled_down_to_the_max_side() {
        let theme = kb_theme::load(&[]).unwrap();
        let s = pen(1, &[[0.0, 0.0], [40000.0, 100.0]]);
        let view = Viewport { pan: [0.0; 2], zoom: 1.0, dpr: 1.0, size: [800.0, 600.0] };
        let size = list_size(&s, &theme, view);
        assert!(size[0] <= theme.stroke.export_max as u32, "{size:?}");
        assert!(list(&[], &theme, &view).is_none());
    }
}
