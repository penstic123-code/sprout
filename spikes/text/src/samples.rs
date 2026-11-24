//! 8.3 要比的内容：三档字号 × 中英文两行，四档系统缩放，以及缩放动画的几个中间值。

pub const SIZES: [f32; 3] = [12.0, 13.0, 15.0];
pub const LINES: [&str; 2] = [
    "中文小字清晰度：永和九年，岁在癸丑，暮春之初。",
    "The quick brown fox jumps over the lazy dog 0123456789",
];
pub const DPRS: [f32; 4] = [1.0, 1.25, 1.5, 2.0];
/// 缩放动画中经过的非整数倍率（关 hinting，和白板动画中一致）。
pub const ZOOMS: [f32; 6] = [1.0, 1.03, 1.07, 1.1, 1.13, 1.17];

/// 逻辑像素下的块尺寸；每一行占 size × 1.7 高。
pub const BLOCK_W: f32 = 460.0;
pub const PAD: f32 = 10.0;

/// 每行（字号, 文本, 逻辑 y）。
pub fn rows() -> Vec<(f32, &'static str, f32)> {
    let mut y = PAD;
    let mut out = Vec::new();
    for s in SIZES {
        for l in LINES {
            out.push((s, l, y));
            y += s * 1.7;
        }
    }
    out
}

pub fn block_h() -> f32 {
    rows().last().map(|(s, _, y)| y + s * 1.7 + PAD).unwrap_or(0.0)
}
