//! 白板这边的 AI 演示（design/ai-demo.md「镜头跟随」「指点」「AI 权限」）：只管状态和规则，画在 ai_board_view.rs。
//! - 镜头：这一轮第一次出现步骤块（演示板有了）时记下当前路径和视口、切到演示板；这一轮结束还原（用户自己离开了那块板就不拽回去）。
//! - 跟随：板里每来一张新卡，还在白板露出来的那块里就不动；出了边才平移一次，只移到刚好看得见，不缩放。
//!   用户在白板上的任何输入停跟这一轮剩下的部分（`stop`），"跟随"钮接着跟（`resume`）。
//! - 「AI 改了 N 张」：命令线程数好（turn_changes.rs）回 `Reply::AiChanged`，这里留着直到保留或撤回。
//! 步骤、指点、卡角小号都从聊天里的步骤块现算，不另存。

use std::collections::HashSet;

use kb_domain::{demo, Id, Snapshot};

use crate::{
    camera::Shot,
    chat::{ChatPane, Entry},
    stage::Stage,
};

#[derive(Default)]
pub struct AiBoard {
    /// 已经切过镜头的那一轮：（会话，用户那句话在聊天条目里的下标）。
    turn: Option<(Option<Id>, usize)>,
    /// 开讲前的镜头和这一轮演示的板（框实例）。
    saved: Option<(Shot, Id)>,
    follow: bool,
    /// 板里已经见过的实例：新来的才考虑跟。
    seen: HashSet<Id>,
    /// 最近一轮在演示板外面改的：（这一轮的操作，几张卡）。
    pub changed: Option<(Vec<String>, usize)>,
}

/// 聊天这一轮（最后一句用户的话之后）里的演示条：演示板（枢纽卡）和步骤。
pub fn this_turn(chat: &ChatPane) -> Option<(Id, &[crate::chat::DemoStep])> {
    let from = chat.entries.iter().rposition(|e| matches!(e, Entry::User(_))).map_or(0, |i| i + 1);
    chat.entries[from..].iter().find_map(|e| if let Entry::Demo { board, steps, .. } = e { Some((*board, steps.as_slice())) } else { None })
}

/// 聊天里讲过这块板的全部步骤，按先后（卡角小号 = 第几步）。
pub fn steps_of(chat: &ChatPane, board: Id) -> Vec<&[Id]> {
    chat.entries.iter().filter_map(|e| if let Entry::Demo { board: b, steps, .. } = e { (*b == board).then_some(steps) } else { None }).flatten().map(|s| s.cards.as_slice()).collect()
}

impl AiBoard {
    /// 正在跟着讲的那块演示板（框实例）：这一轮还在讲、镜头切过去了。
    pub fn showing(&self) -> Option<Id> {
        self.saved.as_ref().map(|(_, f)| *f)
    }

    /// 这一轮还在讲、用户停了跟随：白板上出"跟随"钮。
    pub fn paused(&self) -> bool {
        self.saved.is_some() && !self.follow
    }

    /// 用户在白板上动了手（滚轮、拖、点、键盘）：停跟这一轮剩下的部分。
    pub fn stop(&mut self) {
        self.follow = false;
    }

    pub fn resume(&mut self) {
        self.follow = self.saved.is_some();
    }

    /// 每帧（相机飞完一步之后）：开讲切镜头、讲完还原、跟新卡。area 是白板露出来的那块（屏幕物理像素），fill 同 `[ai_demo] fill`。
    pub fn tick(&mut self, chat: &ChatPane, snap: &Snapshot, stage: &mut Stage, area: [f64; 4], fill: f64, now: f64, theme: &kb_theme::Theme) {
        let running = chat.turn.is_some();
        let key = (chat.session.as_ref().map(|s| s.id), chat.entries.iter().rposition(|e| matches!(e, Entry::User(_))).unwrap_or(0));
        if running && self.turn != Some(key)
            && let Some(f) = this_turn(chat).and_then(|(b, _)| demo::frame(snap, b))
            && let Some(c) = stage.board.drawn()
            && c.spaces.at.contains_key(&f)
        {
            self.turn = Some(key);
            self.saved = Some((stage.camera.save(&stage.view), f));
            self.follow = true;
            self.seen = inside(snap, f).collect();
            stage.camera.open(f, fill, area, &mut stage.view, c);
        }
        let Some((shot, f)) = self.saved.clone() else { return };
        if !running {
            // 讲完：还在那块板里就回到开讲前的镜头；用户自己走开了就不拽回去。
            if stage.camera.path().contains(&f) {
                stage.camera.restore(&shot, &mut stage.view, snap);
            }
            self.saved = None;
            return;
        }
        let new: Vec<Id> = inside(snap, f).filter(|i| !self.seen.contains(i)).collect();
        self.seen.extend(&new);
        let (Some(&last), true, Some(c)) = (new.last(), self.follow && stage.camera.here() == Some(f), stage.board.drawn()) else { return };
        let (Some(&k), Some(i)) = (c.spaces.at.get(&last), snap.instance(last)) else { return };
        let h = c.spaces.items[k].size.map(|v| v / 2.0);
        let (a, b) = (stage.view.to_screen([i.pos[0] - h[0], i.pos[1] - h[1]]), stage.view.to_screen([i.pos[0] + h[0], i.pos[1] + h[1]]));
        // 出了边才挪，只挪到刚好看得见（比露出来的那块还大就对齐左上）。
        let shift = |lo: f64, hi: f64, a0: f64, a1: f64| if lo < a0 || hi - lo > a1 - a0 { a0 - lo } else if hi > a1 { a1 - hi } else { 0.0 };
        let d = [shift(a[0], b[0], area[0], area[2]), shift(a[1], b[1], area[1], area[3])];
        if d != [0.0, 0.0] {
            let mid = stage.view.to_world([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]);
            let s = stage.view.scale();
            let zoom = stage.view.zoom;
            stage.camera.fly_to(&stage.view, [mid[0] - d[0] / s, mid[1] - d[1] / s], zoom, area, now, theme);
        }
    }
}

/// 演示板（框实例 f）里的实例。
fn inside(snap: &Snapshot, f: Id) -> impl Iterator<Item = Id> + '_ {
    snap.instances.iter().filter(move |i| i.parent == Some(f)).map(|i| i.id)
}
