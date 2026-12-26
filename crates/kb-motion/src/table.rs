//! 小状态表：每个可见元素一个稳定 key，记着它正从哪个值走向哪个值。
//! 每帧调用方给出目标值；目标变了就从"当前值"出发重新开始一段过渡，所以中途改主意也是连续的。
//! 一帧里没被问到的元素（离开画面）在 sweep 时丢掉，回到画面时直接是目标值，不会从旧值补动画。

use std::collections::HashMap;

use kb_theme::{Blend, Transition};

use crate::ease;

struct Track<V> {
    from: V,
    to: V,
    start: f64,
    spec: Transition,
    seen: bool,
}

pub struct Motion<V> {
    tracks: HashMap<u64, Track<V>>,
    /// 系统"减少动态效果"打开时，所有时长按 0 处理。
    pub reduced: bool,
    animating: bool,
}

impl<V> Default for Motion<V> {
    fn default() -> Self {
        Self { tracks: HashMap::new(), reduced: false, animating: false }
    }
}

impl<V: Blend + Copy + PartialEq> Motion<V> {
    /// 返回 key 此刻的值。spec 只在目标变化时用到（由调用方按变化的原因选：lod、hover……）。
    /// now 是秒。
    pub fn drive(&mut self, key: u64, target: V, spec: Transition, now: f64) -> V {
        let Some(t) = self.tracks.get_mut(&key) else {
            self.tracks.insert(key, Track { from: target, to: target, start: now, spec, seen: true });
            return target;
        };
        t.seen = true;
        if t.to != target {
            let current = Self::value(t, now, self.reduced);
            *t = Track { from: current, to: target, start: now, spec, seen: true };
        }
        let v = Self::value(t, now, self.reduced);
        if v != t.to {
            self.animating = true;
        }
        v
    }

    /// 同 `drive`，但这个 key 还没有轨道时从 `from` 出发走向 target（而不是直接落在 target 上）：
    /// 元素第一次出现却要从别的位置过渡过来（聚焦、树状图把卡拉到临时位置）用。已有轨道就和 `drive` 一样。
    pub fn drive_from(&mut self, key: u64, from: V, target: V, spec: Transition, now: f64) -> V {
        if !self.tracks.contains_key(&key) {
            self.tracks.insert(key, Track { from, to: from, start: now, spec, seen: true });
        }
        self.drive(key, target, spec, now)
    }

    /// key 此刻走向的目标和此刻的值（没有轨道是 None）：调用方按"这次目标变了哪一项、上一段走完没有"选过渡时长用。
    pub fn track(&self, key: u64, now: f64) -> Option<(&V, V)> {
        self.tracks.get(&key).map(|t| (&t.to, Self::value(t, now, self.reduced)))
    }

    fn value(t: &Track<V>, now: f64, reduced: bool) -> V {
        let ms = if reduced { 0.0 } else { t.spec.ms };
        if ms <= 0.0 {
            return t.to;
        }
        let k = ((now - t.start) * 1000.0 / ms as f64) as f32;
        if k >= 1.0 { t.to } else { ease::lerp(&t.from, &t.to, ease::apply(t.spec.ease, k)) }
    }

    /// 所有元素都已停在 v（没有在走的过渡、目标也是 v）：调用方这一帧可以不逐个 drive，表在 sweep 时清空。
    pub fn rest(&self, now: f64, v: V) -> bool {
        self.tracks.values().all(|t| t.to == v && Self::value(t, now, self.reduced) == v)
    }

    /// 一帧结束：丢掉没被问到的元素，返回是否还有过渡在跑（有才继续重绘）。
    pub fn sweep(&mut self) -> bool {
        self.tracks.retain(|_, t| std::mem::take(&mut t.seen));
        std::mem::take(&mut self.animating)
    }
}
