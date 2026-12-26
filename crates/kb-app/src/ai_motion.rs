//! AI 落卡、挪卡的动画（design/ai-demo.md「指点」：新卡从上方快速落下；「AI 权限」：挪动有动画）。省动效设置下只出现、直接到位。
//! 只是画面：数据早已写好，白板按 `offsets` 把这几张画在偏开一点的地方（kb-scene `Ui::shift`），kb-motion 把偏移走回 0。
//! 一个入口 `play`：AI 新放的卡落下、点步骤片重放那一步、AI 挪的卡从旧位置滑过来都走它。
//! 认"AI 改的"：比较白板正在画的那份快照前后两版，这一轮还在讲、或在这一轮结束前就写好的那几版里的变化才算；
//! 用户自己选着的卡（拖动的就是选中的）不算，框不滑（框的位置跟着子项现算，滑它会拖着里面的卡一起晃）。

use std::{collections::{HashMap, HashSet}, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
use kb_theme::{Theme, Transition};

use crate::background::Latest;

/// 一张卡正在走的一段：kb-motion 的轨道 key（每次重放换新的，旧轨道没人问就被扫掉）、起点偏移、过渡。
struct Run {
    key: u64,
    from: [f32; 2],
    spec: Transition,
}

/// 后台线程算好的前后快照差异：新出现的卡、同空间挪了位置的卡（含旧位置到新位置的偏移）。
struct Diff {
    fresh: Vec<Id>,
    moved: Vec<(Id, [f64; 2])>,
}

#[derive(Default)]
pub struct AiMotion {
    slide: Motion<[f32; 2]>,
    live: HashMap<Id, Run>,
    serial: u64,
    /// 上一版快照的只读引用（O(1) 克隆，非 AI 轮次零扫描零分配）。
    prev: Option<Arc<Snapshot>>,
    /// 后台计算快照差异的通道（大库在 AI 轮次也不阻塞界面线程）。
    diff_work: Latest<Diff>,
    /// 这一轮还在讲时界面手里最新的快照版本：结束后白板才画到的、不晚于它的版本也算 AI 的（后台建缓存比聊天的 Done 慢几帧）。
    upto: u64,
    running: bool,
    /// 这一帧的偏移（局部单位），借给 kb-scene。
    offsets: HashMap<Id, [f64; 2]>,
    /// 这一帧刚认出的 AI 新放、挪动的实例（先挪的在前）：镜头跟着它们走（ai_board.rs）。
    written: Vec<Id>,
}

impl AiMotion {
    /// 让这几张卡从 from（局部单位的偏移）走回原位。同一张正在走的从头再走。
    pub fn play(&mut self, ids: impl IntoIterator<Item = Id>, from: [f64; 2], spec: Transition) {
        for id in ids {
            self.serial += 1;
            self.live.insert(id, Run { key: self.serial, from: from.map(|v| v as f32), spec });
        }
    }

    /// 落下：从上方 `[ai_demo] drop`（屏上逻辑像素，按此刻的缩放换成局部单位）落到原位。新卡和步骤片重放共用。
    pub fn drop(&mut self, ids: impl IntoIterator<Item = Id>, zoom: f64, theme: &Theme) {
        self.play(ids, [0.0, -f64::from(theme.ai_demo.drop) / zoom], theme.transition("ai_drop"));
    }

    /// 每帧画白板之前：drawn 是白板正在画的那份快照，latest 是界面手里最新的版本，running = 这一轮还在讲。
    /// mine 是用户自己选着的卡。返回还有没有在走的（有就接着重画）。
    #[allow(clippy::too_many_arguments)]
    pub fn tick(&mut self, drawn: &Arc<Snapshot>, latest: u64, running: bool, mine: &HashSet<Id>, zoom: f64, theme: &Theme, now: f64, reduced: bool) -> bool {
        if running || self.running {
            self.upto = self.upto.max(latest);
        }
        self.running = running;
        self.written.clear();
        if let Some(diff) = self.diff_work.take() {
            let move_spec = theme.transition("ai_move");
            for &(id, delta) in &diff.moved {
                if !mine.contains(&id) {
                    self.play([id], delta, move_spec);
                    self.written.push(id);
                }
            }
            let fresh: Vec<Id> = diff.fresh.iter().copied().filter(|id| !mine.contains(id)).collect();
            self.written.extend(&fresh);
            self.drop(fresh, zoom, theme);
        }
        if self.prev.as_ref().is_none_or(|p| p.rev != drawn.rev) {
            let active = running || drawn.rev <= self.upto;
            if active
                && let Some(old) = self.prev.clone()
            {
                let next = drawn.clone();
                self.diff_work.submit(move || compute_diff(&old, &next));
            }
            self.prev = Some(drawn.clone());
        }
        self.slide.reduced = reduced;
        self.offsets.clear();
        let (slide, offsets) = (&mut self.slide, &mut self.offsets);
        self.live.retain(|id, r| {
            let v = slide.drive_from(r.key, r.from, [0.0, 0.0], r.spec, now);
            offsets.insert(*id, v.map(f64::from));
            v != [0.0, 0.0]
        });
        self.slide.sweep();
        !self.live.is_empty()
    }

    /// 这一帧刚认出的 AI 写的实例（新放的、挪的）。
    pub fn written(&self) -> &[Id] {
        &self.written
    }

    /// 这一帧有偏移的卡（没有就是 None，白板照常画）。
    pub fn offsets(&self) -> Option<&HashMap<Id, [f64; 2]>> {
        (!self.offsets.is_empty()).then_some(&self.offsets)
    }
}

/// 后台线程比较两版快照：新出现的（或换了空间的）落下；同一空间里挪了的非框实例从旧位置滑过来。
fn compute_diff(old: &Snapshot, now: &Snapshot) -> Diff {
    let old_map: HashMap<Id, (Id, Option<Id>, [f64; 2])> = old.instances.iter().map(|i| (i.id, (i.region, i.parent, i.pos))).collect();
    let frames: HashSet<Id> = now.instances.iter().filter_map(|i| i.parent).collect();
    let mut fresh = Vec::new();
    let mut moved = Vec::new();
    for i in &now.instances {
        match old_map.get(&i.id) {
            Some(&(r, p, before)) if r == i.region && p == i.parent => {
                if before != i.pos && !frames.contains(&i.id) {
                    moved.push((i.id, [before[0] - i.pos[0], before[1] - i.pos[1]]));
                }
            }
            _ => fresh.push(i.id),
        }
    }
    Diff { fresh, moved }
}
