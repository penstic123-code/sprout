//! 聚焦拉出：聚焦的这一圈都拉到当前空间里画（位置是当前空间的坐标），不管它原来收在哪一层；walk.rs 跳过它们。
//! 进出聚焦时这一圈平滑移到临时位置 / 回位（位置和大小各一条 kb-motion 过渡），退出后回位走完之前仍拉上一圈，
//! 成员从临时位置滑回去，不在退出那一帧当场消失。

use std::collections::HashSet;

use kb_domain::Id;
use kb_motion::Motion;

use super::Cx;
use crate::{cull::Key, ui::Focus, walk::Pick};

pub struct Pull {
    /// 上一帧聚焦的是哪一圈（成员的指纹）：变了的这一帧样式按 [motion] focus 过渡。
    key: Option<u64>,
    /// 最近一次聚焦的那一圈（实例 id）：退出后它们还在回位。
    ring: HashSet<Id>,
    /// 聚焦时每个实例相对它在当前空间位置的偏移（当前空间单位）。
    shift: Motion<[f32; 2]>,
    /// 这一圈成员的大小（框里展开的子项缩着画，拉到当前空间里是原大小；回位时反过来）。
    grow: Motion<f32>,
    /// 上一帧所有临时位置、大小的过渡都走完了：这一帧屏外的成员不用画、不用问 kb-motion。
    settled: bool,
    /// 临时位置里的这一圈在当前缓存里的下标和目标位置（聚焦换了、缓存重建才重算，每帧只扫这张表）。
    pulled: Pulled,
}

/// 临时位置里的成员：（缓存里的下标、目标位置）和下标的集合。
/// key =（聚焦序号，缓存的 key）；回位中序号是 None，成员取上一圈（`ring`），目标位置用不上。
#[derive(Default)]
struct Pulled {
    key: Option<(Option<u64>, Key)>,
    items: Vec<(usize, [f64; 2])>,
    set: HashSet<usize>,
}

impl Default for Pull {
    fn default() -> Self {
        Pull { key: None, ring: HashSet::new(), shift: Motion::default(), grow: Motion::default(), settled: true, pulled: Pulled::default() }
    }
}

impl Pull {
    pub fn set_reduced_motion(&mut self, on: bool) {
        self.shift.reduced = on;
        self.grow.reduced = on;
    }

    /// 记下这一帧聚焦的是哪一圈；换了返回 true。
    pub fn refocus(&mut self, focus: Option<&Focus>) -> bool {
        let key = focus.map(|f| f.serial);
        let changed = key != self.key;
        self.key = key;
        if changed && let Some(f) = focus {
            self.ring = f.at.keys().copied().collect();
        }
        changed
    }

    /// 过渡还在走（或这一帧刚换聚焦）：这一圈都要画、都要问 kb-motion。
    fn busy(&self, cx: &Cx) -> bool {
        cx.changed.focus || !self.settled
    }

    /// 这一帧拉走的成员（缓存下标）：walk 跳过它们，`push` 另画。聚焦时拉的是聚焦的这一圈；
    /// 退出后回位没走完，仍拉上一圈（按当前空间的位置画，过渡把它们从临时位置带回来）。
    pub fn update(&mut self, cx: &Cx, cull: Key) -> &HashSet<usize> {
        let sp = cx.sp;
        let want = match cx.ui.focus {
            Some(f) => Some((Some(f.serial), cull)),
            None if self.busy(cx) => Some((None, cull)),
            None => None,
        };
        if self.pulled.key != want {
            let mut items: Vec<_> = match cx.ui.focus {
                Some(f) => f.at.iter().filter_map(|(id, &t)| sp.at.get(id).map(|&k| (k, t))).collect(),
                None if want.is_some() => self.ring.iter().filter_map(|id| sp.at.get(id)).map(|&k| (k, [0.0, 0.0])).collect(),
                None => Vec::new(),
            };
            // focus / ring 是 HashMap / HashSet：按下标排定，这一圈叠在一起时谁压谁才不会每次运行都变。
            items.sort_unstable_by_key(|&(k, _)| k);
            self.pulled = Pulled { key: want, set: items.iter().map(|&(k, _)| k).collect(), items };
        }
        &self.pulled.set
    }

    /// 拉走的成员（`update` 之后）。
    pub fn set(&self) -> &HashSet<usize> {
        &self.pulled.set
    }

    /// 把拉走的成员加进 picks，再让这一圈（含 walk 挑出来的）按过渡走到临时位置和大小。
    /// 过渡还在走时全部都画；走完了，目标位置在视口外的成员不用管（画不到、也不再动）。
    /// 聚焦时按原大小画；回位时按它在原来那一层的大小（框里的缩着），大小的过渡从原大小缩回去。
    pub fn push(&mut self, cx: &Cx, picks: &mut Vec<Pick>) {
        let (sp, snap, cur, view) = (cx.sp, cx.snap, cx.cur, cx.view);
        let focus = cx.ui.focus.map(|f| &f.at);
        let busy = self.busy(cx);
        let pad = sp.config.geometry.slot[0].max(sp.config.geometry.slot[1]);
        let (lo, hi) = (view.to_world([0.0, 0.0]), view.to_world(view.size));
        let natural = |k: usize| sp.scale_of(sp.items[k].space) / sp.scale_of(cur);
        let inside = |t: [f64; 2]| t[0] >= lo[0] - pad && t[0] <= hi[0] + pad && t[1] >= lo[1] - pad && t[1] <= hi[1] + pad;
        for &(k, t) in &self.pulled.items {
            if busy || inside(t) {
                let size = if focus.is_some() { 1.0 } else { natural(k) };
                picks.push(Pick { item: k, at: sp.pos_in(snap, k, cur), k: size, alpha: 1.0, lvl: cx.level, small: false });
            }
        }
        // 走完且不聚焦时不逐个问 kb-motion。这一帧刚换的，没有轨道的成员从原来的位置、大小出发（kb-motion 的新轨道否则直接到目标）。
        if focus.is_none() && !busy {
            return;
        }
        let spec = cx.theme.transition("focus");
        for p in picks {
            let id = snap.instances[sp.items[p.item].inst].id;
            if !self.ring.contains(&id) {
                continue;
            }
            let target = focus.and_then(|f| f.get(&id)).map_or([0.0, 0.0], |t| [(t[0] - p.at[0]) as f32, (t[1] - p.at[1]) as f32]);
            let (seed, k) = (id.seed(), p.k as f32);
            let (s, k) = if cx.changed.focus {
                (self.shift.drive_from(seed, [0.0, 0.0], target, spec, cx.now), self.grow.drive_from(seed, if focus.is_some() { natural(p.item) as f32 } else { 1.0 }, k, spec, cx.now))
            } else {
                (self.shift.drive(seed, target, spec, cx.now), self.grow.drive(seed, k, spec, cx.now))
            };
            p.at = [p.at[0] + s[0] as f64, p.at[1] + s[1] as f64];
            p.k = k as f64;
        }
    }

    /// 帧末：丢掉走完的轨道；还有在走的返回 true（下一帧这一圈仍全部要画）。
    pub fn sweep(&mut self) -> bool {
        let shifting = self.shift.sweep() | self.grow.sweep();
        self.settled = !shifting;
        shifting
    }
}
