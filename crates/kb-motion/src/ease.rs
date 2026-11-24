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
    }
}

/// 两份样式按进度插值：逐个数字字段 a + (b - a)·k。
pub fn lerp<V: kb_theme::Blend>(a: &V, b: &V, k: f32) -> V {
    a.blend(b, &mut |x, y| x + (y - x) * k)
}
