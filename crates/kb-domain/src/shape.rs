//! 标准形状的控制点（design/ink.md「好画」）：直线、矩形、椭圆。形状几何准确，手绘感只来自画笔的笔触。
//! 命令层（AI 画框、画圈）和白板的形状辅助共用这里，所以两边画出来的形状一模一样。点是 [x, y, 压力]。

use std::f64::consts::TAU;

/// 直线（箭头也是它，箭头头由笔迹的 arrow 画）。
pub fn line(a: [f64; 2], b: [f64; 2]) -> Vec<[f64; 3]> {
    vec![[a[0], a[1], 1.0], [b[0], b[1], 1.0]]
}

/// 矩形 [x0, y0, x1, y1]。拐角的点重复一次：Catmull-Rom 在重复点处切线为零，边是直的、角是尖的。
pub fn rect(r: [f64; 4]) -> Vec<[f64; 3]> {
    let c = [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]], [r[0], r[1]]];
    c.iter().flat_map(|p| [[p[0], p[1], 1.0]; 2]).collect()
}

/// 内切于框 r 的椭圆。从左上方起笔，多画一小段和起点叠上，像手画的圈一样首尾不留缝。
pub fn ellipse(r: [f64; 4]) -> Vec<[f64; 3]> {
    let (cx, cy, rx, ry) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0, (r[2] - r[0]) / 2.0, (r[3] - r[1]) / 2.0);
    const N: usize = 24;
    let start = -0.6 * std::f64::consts::PI;
    (0..=N + 2).map(|k| start + TAU * k as f64 / N as f64).map(|a| [cx + rx * a.cos(), cy + ry * a.sin(), 1.0]).collect()
}
