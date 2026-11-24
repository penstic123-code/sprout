//! 一维平滑噪声：整数格点上取随机值，中间用平滑曲线连接。同一个种子永远给出同一条曲线，
//! 所以拿元素 id 当种子，拖动、缩放时笔触不闪。
//! 笔触用的哈希和实验室 lab/pencil.js 的 hash32 逐位相同（32 位、回绕运算），两边像素一致。

/// 把 64 位整数打散（splitmix64）。界面控件 id 用它；笔触用下面的 hash32。
pub fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// 32 位整数哈希，同 lab/pencil.js 的 hash。
pub fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// 0..1 的随机数。
pub fn unit(seed: u32) -> f32 {
    (hash32(seed) as f64 / 4_294_967_296.0) as f32
}

/// -1..1 的随机数。
pub fn signed(seed: u32) -> f32 {
    (hash32(seed) as f64 / 2_147_483_648.0 - 1.0) as f32
}

/// x 处的噪声值，-1..1，连续且平滑。
pub fn smooth(seed: u32, x: f32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let i = i as i32;
    let a = signed(seed ^ hash32(i as u32));
    let b = signed(seed ^ hash32(i.wrapping_add(1) as u32));
    a + (b - a) * f * f * (3.0 - 2.0 * f)
}

/// 首尾相接的噪声：闭合轮廓用，绕一圈回到起点时值接得上。
/// 做法是把 [0, len) 和 [-len, 0) 两段按位置交叉淡化。
pub fn looped(seed: u32, x: f32, len: f32) -> f32 {
    let t = if len > 0.0 { x / len } else { 0.0 };
    smooth(seed, x) * (1.0 - t) + smooth(seed, x - len) * t
}
