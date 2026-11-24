//! 一维平滑噪声：整数格点上取随机值，中间用平滑曲线连接。同一个种子永远给出同一条曲线，
//! 所以拿元素 id 当种子，拖动、缩放时笔触不闪。

/// 把 64 位整数打散（splitmix64）。
pub fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// -1..1 的随机数。
pub fn signed(seed: u64) -> f32 {
    (hash(seed) >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}

/// x 处的噪声值，-1..1，连续且平滑。
pub fn smooth(seed: u64, x: f32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let a = signed(seed ^ hash(i as i64 as u64));
    let b = signed(seed ^ hash((i as i64 + 1) as u64));
    let k = f * f * (3.0 - 2.0 * f);
    a + (b - a) * k
}

/// 首尾相接的噪声：闭合轮廓用，绕一圈回到起点时值和斜率都接得上。
/// 做法是把 [0, len) 和 [-len, 0) 两段按位置交叉淡化。
pub fn looped(seed: u64, x: f32, len: f32) -> f32 {
    let t = if len > 0.0 { x / len } else { 0.0 };
    smooth(seed, x) * (1.0 - t) + smooth(seed, x - len) * t
}
