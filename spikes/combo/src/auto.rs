//! 自动模式：按脚本平移、缩放、改窗口大小，跑完打印统计并截一张图，然后退出。
//! 这样 8.1 的大部分检查不需要人坐在电脑前操作。

use std::time::Instant;

use vello::kurbo::Vec2;

use crate::camera::Camera;

/// 前几十帧在编译着色器，不计入帧时间。
const WARMUP: usize = 30;
/// 每隔多少帧换一次窗口大小。
const RESIZE_EVERY: u32 = 150;
pub const SIZES: [(u32, u32); 2] = [(1280, 800), (960, 640)];

pub struct Auto {
    pub total: u32,
    pub frame: u32,
    base: Vec2,
    last: Option<Instant>,
    times_ms: Vec<f64>,
}

impl Auto {
    pub fn new(total: u32, cam: &Camera) -> Self {
        Self { total, frame: 0, base: cam.pan, last: None, times_ms: Vec::new() }
    }

    /// 推进一帧：改相机；到点时返回要换的窗口尺寸。
    pub fn step(&mut self, cam: &mut Camera) -> Option<(u32, u32)> {
        let now = Instant::now();
        if let Some(t) = self.last.replace(now) {
            self.times_ms.push((now - t).as_secs_f64() * 1000.0);
        }
        let k = self.frame as f64;
        // 缩放在 0.15 ～ 2.4 之间来回，覆盖点、标签、卡片三级；同时绕圈平移。
        cam.zoom = 0.6 * (1.4 * (k * 0.02).sin()).exp();
        cam.pan = self.base + Vec2::new((k * 0.013).sin(), (k * 0.017).cos() - 1.0) * 300.0 * cam.dpr;
        self.frame += 1;
        (self.frame % RESIZE_EVERY == 0).then(|| SIZES[(self.frame / RESIZE_EVERY) as usize % 2])
    }

    pub fn done(&self) -> bool {
        self.frame >= self.total
    }

    /// (平均帧率, 95% 帧时间毫秒)
    pub fn stats(&self) -> (f64, f64) {
        let mut t: Vec<f64> = self.times_ms.iter().skip(WARMUP).copied().collect();
        if t.is_empty() {
            return (0.0, 0.0);
        }
        let avg = t.iter().sum::<f64>() / t.len() as f64;
        t.sort_by(f64::total_cmp);
        (1000.0 / avg, t[t.len() * 95 / 100])
    }
}
