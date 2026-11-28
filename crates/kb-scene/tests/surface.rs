//! 材质纹样在略缩图缩放档的回归测试：验证多尺度八度倍增保留格线纹路且有界。

use kb_scene::{
    draw::Prim,
    surface::{Ruler, paint},
};
use kb_theme::{Rgba, SurfaceStyle};

fn grid_style() -> SurfaceStyle {
    SurfaceStyle { grid: 20.0, width: 1.0, legible: 8.0, ink: Rgba([0.2, 0.4, 0.7, 0.3]), ..SurfaceStyle::default() }
}

#[test]
fn thumbnail_keeps_grid_texture_via_octave_doubling() {
    let mut out = Vec::new();
    // 缩小到 0.15x（raw = 3.0 < legible = 8.0）：按八度倍增仍保留格线纹路，不淡隐成白板。
    paint(&mut out, [0.0, 0.0, 200.0, 140.0], [8.0, 1.0], &grid_style(), Ruler { unit: 0.15, origin: [0.0; 2] }, 1.0, 1.0);
    let lines = out.iter().filter(|p| matches!(p, Prim::Line { .. })).count();
    assert!(lines > 0, "expected grid lines to remain visible at thumbnail zoom");
    assert!(lines <= 512 * 4, "expected bounded grid line count, got {lines}");
}

#[test]
fn huge_surface_caps_line_count() {
    let mut out = Vec::new();
    paint(&mut out, [0.0, 0.0, 100_000.0, 100_000.0], [0.0, 1.0], &grid_style(), Ruler { unit: 1.0, origin: [0.0; 2] }, 1.0, 1.0);
    let lines = out.iter().filter(|p| matches!(p, Prim::Line { .. })).count();
    assert!(lines <= 512 * 2, "expected huge surface lines capped, got {lines}");
}
