//! 吸附规则（ui-redesign.md「白板编辑规矩」移动、改大小）：吸网格、只拖一张时吸别的卡的边 / 中线、改大小时动的那条边吸网格。
//! 纯函数，没有状态、不分配：坐标都是当前空间的世界单位，容差由调用方从屏幕像素换好。画对齐线在 marks.rs。

/// [x0, y0, x1, y1]，世界单位。
pub type Box2 = [f64; 4];

/// 一条对齐线：axis 0 是竖线（x = at），1 是横线（y = at）；span 是它在另一轴上从哪到哪（盖住两张卡）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub axis: usize,
    pub at: f64,
    pub span: [f64; 2],
}

/// 拖动吸好之后：拖着的东西该再挪多少，每轴最多一条对齐线。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Snapped {
    pub nudge: [f64; 2],
    pub guides: [Option<Guide>; 2],
}

/// 吸到 step 的整数倍；step 不大于 0 就不吸。
pub fn grid(v: f64, step: f64) -> f64 {
    if step > 0.0 { (v / step).round() * step } else { v }
}

/// 一个框在某轴上的三条线：起边、中线、止边。
fn lines(r: &Box2, a: usize) -> [f64; 3] {
    [r[a], (r[a] + r[a + 2]) / 2.0, r[a + 2]]
}

/// 拖动：r 是拖着的东西此刻（没吸之前）的外框。每一轴先找 others（只拖一张时才给）里离得最近、不超过 tol 的边或中线，
/// 有就对齐它并出一条线；没有就让起边吸 step 网格。多选拖动不给 others，只吸网格。
pub fn drag<'a>(r: Box2, others: impl Iterator<Item = &'a Box2> + Clone, tol: f64, step: f64) -> Snapped {
    let mut out = Snapped::default();
    for a in 0..2 {
        let mine = lines(&r, a);
        // 最近的那一对：（要挪多少，对着的那张卡）。
        let mut best: Option<(f64, &Box2)> = None;
        for o in others.clone() {
            for t in lines(o, a) {
                for m in mine {
                    let d = t - m;
                    if d.abs() <= tol && best.is_none_or(|(b, _)| d.abs() < b.abs()) {
                        best = Some((d, o));
                    }
                }
            }
        }
        match best {
            Some((d, o)) => {
                out.nudge[a] = d;
                let b = 1 - a;
                // 线落在对齐的那个坐标上：挪过以后拖着的框和对方有一条线重合，取重合那条。
                let at = lines(&r, a).into_iter().map(|m| m + d).find(|v| lines(o, a).iter().any(|t| (t - v).abs() < 1e-6)).unwrap_or(r[a] + d);
                out.guides[a] = Some(Guide { axis: a, at, span: [r[b].min(o[b]), r[b + 2].max(o[b + 2])] });
            }
            None => out.nudge[a] = grid(r[a], step) - r[a],
        }
    }
    out
}

/// 改大小怎么改：ratio 锁比例（照片，或按住 Shift），centre 从中心往两边长（按住 Alt），min 是最小 [宽, 高]。
#[derive(Clone, Copy, Debug)]
pub struct Resize {
    pub ratio: bool,
    pub centre: bool,
    pub min: [f64; 2],
    pub step: f64,
}

/// 改大小：rect 是按下时的外框，handle 是抓着哪个手柄（每轴 -1 起边 / 0 不动 / 1 止边），p 是指针。
/// 动的那条边吸网格；不动的边留在原处（centre 时中心不动、两边对称）。锁比例时角手柄按宽说了算，边手柄另一轴从中线往两边长。
pub fn resize(rect: Box2, handle: [i8; 2], p: [f64; 2], how: Resize) -> Box2 {
    let c = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
    let size0 = [rect[2] - rect[0], rect[3] - rect[1]];
    // 每轴的新长度（没抓的轴不变）。
    let mut len = size0;
    for a in 0..2 {
        let h = f64::from(handle[a]);
        if h == 0.0 {
            continue;
        }
        let edge = grid(p[a], how.step);
        len[a] = if how.centre { (edge - c[a]) * h * 2.0 } else { (edge - if h > 0.0 { rect[a] } else { rect[a + 2] }) * h };
    }
    // 锁比例时用原尺寸求最小比例。拖到或越过对角时，当前宽高可能为零或负数。
    if how.ratio && size0[0] > 0.0 && size0[1] > 0.0 {
        let axis = usize::from(handle[0] == 0);
        let k = (len[axis] / size0[axis]).max(how.min[0] / size0[0]).max(how.min[1] / size0[1]);
        len = size0.map(|v| v * k);
    } else {
        len = [len[0].max(how.min[0]), len[1].max(how.min[1])];
    }
    let mut out = rect;
    for a in 0..2 {
        let h = handle[a];
        // 中心不动：centre，或这一轴没抓（锁比例时跟着变）。
        let (lo, hi) = if how.centre || h == 0 {
            (c[a] - len[a] / 2.0, c[a] + len[a] / 2.0)
        } else if h > 0 {
            (rect[a], rect[a] + len[a])
        } else {
            (rect[a + 2] - len[a], rect[a + 2])
        };
        out[a] = lo;
        out[a + 2] = hi;
    }
    out
}

#[cfg(test)]
#[test]
fn ratio_resize_stops_at_minimum_when_crossing_opposite_corner() {
    let how = Resize { ratio: true, centre: false, min: [120.0, 72.0], step: 8.0 };
    let (x, y) = (24.0, -16.0);
    let rect = [x, y, x + 240.0, y + 120.0];
    for p in [[x, y], [x - 48.0, y - 8.0]] {
        let to = resize(rect, [1, 1], p, how);
        assert_eq!([to[0], to[1]], [x, y]);
        assert_eq!([to[2] - x, to[3] - y], [144.0, 72.0]);
    }
}
