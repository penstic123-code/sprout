//! 带速度的弹簧：按 key 记位置和速度，中途改目标不断速度（桌面上拖、抬起、倾斜、打开、浮起、缩放、远看各一根）。
//! 和 `table.rs` 的按时长过渡是两种东西：这里没有时长，停在哪由劲度和阻尼决定。
//! 整个程序只有 kb-motion 做插值；场景只读值和速度（`velocity`），不自己求导。

use std::collections::HashMap;

use kb_theme::Spring;

/// 积分步长上限（秒）：一帧超过它就切成几小步，掉帧时弹簧也不发散。是数值稳定性的界，不是外观，所以不进主题。
const SUBSTEP: f32 = 1.0 / 240.0;
/// 一次 `drive` 最多走多少秒：窗口卡住、最小化后回来时 dt 可能是几秒，弹簧不该一下跳完。各调用方不再自己封顶。
const MAX_DT: f32 = 0.05;

struct Track {
    x: f32,
    v: f32,
    to: f32,
    seen: bool,
}

#[derive(Default)]
pub struct Springs {
    tracks: HashMap<u64, Track>,
    /// 系统"减少动态效果"打开时，弹簧直接落在终点、速度为 0。
    pub reduced: bool,
    animating: bool,
}

impl Springs {
    /// 把 key 的目标设成 target，往前走 dt 秒，返回此刻的位置。
    /// 第一次见到的 key 直接停在 target 上（和 `Motion::drive` 一样：出现时不补动画）。
    pub fn drive(&mut self, key: u64, target: f32, spec: Spring, dt: f32) -> f32 {
        let t = self.tracks.entry(key).or_insert(Track { x: target, v: 0.0, to: target, seen: true });
        t.seen = true;
        t.to = target;
        if self.reduced {
            (t.x, t.v) = (target, 0.0);
            return t.x;
        }
        let dt = dt.min(MAX_DT);
        let c = 2.0 * spec.damping * spec.stiffness.sqrt();
        let n = (dt / SUBSTEP).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as u32 {
            t.v += (spec.stiffness * (t.to - t.x) - c * t.v) * h;
            t.x += t.v * h;
        }
        if (t.to - t.x).abs() <= spec.rest && t.v.abs() <= spec.rest * 10.0 {
            (t.x, t.v) = (t.to, 0.0);
        } else {
            self.animating = true;
        }
        t.x
    }

    /// 拖着时位置直接跟手（不追、不滞后）：x 是此刻手指对应的位置，速度按上一帧到这一帧算，松手后 `drive` 带着这个速度接着走。
    pub fn hold(&mut self, key: u64, x: f32, dt: f32) -> f32 {
        let t = self.tracks.entry(key).or_insert(Track { x, v: 0.0, to: x, seen: true });
        if dt > 0.0 {
            t.v = (x - t.x) / dt;
        }
        (t.x, t.to, t.seen) = (x, x, true);
        x
    }

    /// key 此刻的速度（每秒）；没有这个 key 是 0。拖动时顺着运动方向倾斜读它。
    pub fn velocity(&self, key: u64) -> f32 {
        self.tracks.get(&key).map_or(0.0, |t| t.v)
    }

    /// 一帧结束：丢掉没被问到的 key，返回是否还有弹簧在动（有才继续重绘）。
    pub fn sweep(&mut self) -> bool {
        self.tracks.retain(|_, t| std::mem::take(&mut t.seen));
        std::mem::take(&mut self.animating)
    }
}
