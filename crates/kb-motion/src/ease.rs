//! 缓动曲线：进度 0–1 → 0–1。

use kb_theme::Ease;

pub fn apply(ease: Ease, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match ease {
        Ease::Linear => t,
        Ease::OutQuad => 1.0 - (1.0 - t).powi(2),
        Ease::OutCubic => 1.0 - (1.0 - t).powi(3),
        Ease::InOutCubic if t < 0.5 => 4.0 * t.powi(3),
        Ease::InOutCubic => 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0,
        Ease::Bezier(p) => bezier(p, t),
    }
}

/// CSS cubic-bezier(x1, y1, x2, y2)：先由 x 反解曲线参数 s，再取 y(s)。
/// 牛顿迭代几步（曲线平滑，通常三四步就到）；斜率太小时退回二分，x 在 0–1 上单调所以二分一定收敛。
fn bezier([x1, y1, x2, y2]: [f32; 4], x: f32) -> f32 {
    // 一维三次贝塞尔（端点 0、1）：B(s) = 3(1−s)²s·a + 3(1−s)s²·b + s³
    let curve = |a: f32, b: f32, s: f32| ((1.0 - 3.0 * b + 3.0 * a) * s + (3.0 * b - 6.0 * a)) * s * s + 3.0 * a * s;
    let slope = |a: f32, b: f32, s: f32| (3.0 * (1.0 - 3.0 * b + 3.0 * a) * s + 2.0 * (3.0 * b - 6.0 * a)) * s + 3.0 * a;
    let mut s = x;
    for _ in 0..8 {
        let (err, d) = (curve(x1, x2, s) - x, slope(x1, x2, s));
        if err.abs() < 1e-5 {
            return curve(y1, y2, s);
        }
        if d.abs() < 1e-6 {
            break;
        }
        s = (s - err / d).clamp(0.0, 1.0);
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    s = x;
    for _ in 0..30 {
        let v = curve(x1, x2, s);
        if (v - x).abs() < 1e-5 {
            break;
        }
        if v < x { lo = s } else { hi = s }
        s = (lo + hi) / 2.0;
    }
    curve(y1, y2, s)
}

/// 两份样式按进度插值：逐个数字字段 a + (b - a)·k。
pub fn lerp<V: kb_theme::Blend>(a: &V, b: &V, k: f32) -> V {
    a.blend(b, &mut |x, y| x + (y - x) * k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_matches_css() {
        // 端点；直线 (0,0,1,1) 就是线性；ease (.25,.1,.25,1) 在 x=0.5 处约 0.8024（浏览器的值）
        assert_eq!(bezier([0.2, 0.8, 0.2, 1.0], 0.0), 0.0);
        assert!((bezier([0.2, 0.8, 0.2, 1.0], 1.0) - 1.0).abs() < 1e-4);
        assert!((bezier([0.0, 0.0, 1.0, 1.0], 0.3) - 0.3).abs() < 1e-4);
        assert!((bezier([0.25, 0.1, 0.25, 1.0], 0.5) - 0.8024).abs() < 2e-3);
        // 弹簧 (.3,1.3,.5,1) 会冲过 1
        assert!((1..10).map(|i| bezier([0.3, 1.3, 0.5, 1.0], i as f32 / 10.0)).any(|y| y > 1.0));
    }
}
