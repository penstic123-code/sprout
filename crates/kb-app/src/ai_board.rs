//! 白板这边的 AI 演示（design/ai-demo.md「镜头跟随」「指点」「目标白板」）：只管镜头的状态和规则，画在 ai_board_view.rs。
//! 一条规矩，不分哪块板：一轮里 AI 在哪块板上放卡、挪卡（ai_motion.rs 认出的、白板正在画的快照前后两版的差），镜头就跟到哪。
//! - 那张卡不在眼前这张纸上（单独打开的板、演示板、独立地图和主地图互为别的纸）：切过去，框走 camera.rs `open`（单独的板打开、
//!   地图上的子白板飞过去装下）；根空间上的卡先回主地图。第一次切之前记下镜头。
//! - 同一张纸上：卡还在白板露出来的那块里就不动；出了边才平移一次，只移到刚好看得见，不缩放。
//! - 这一轮镜头只归一个主人：用户在白板上的任何输入、点聊天里的步骤片（nav.rs `show_step`）都停跟这一轮剩下的部分（`stop`），"跟随"钮接着跟（`resume`）。
//! - 这一轮结束：镜头去过演示板、还看着它就还原到这一轮开头（用户自己离开了就不拽回去）；普通白板留在那里，板上那条「AI 改了 N 张」要人看。
//! 「AI 改了 N 张」存在聊天栏（`ChatPane::changed`，回复到的时候开着别的页也不丢），落卡挪卡的动画在 ai_motion.rs。
//! 步骤、指点、卡角小号都从聊天里的步骤块现算，不另存。

use kb_domain::{board, Id, Snapshot};

use crate::{
    camera::{self, Shot},
    chat::{ChatPane, Entry},
    stage::Stage,
};

#[derive(Default)]
pub struct AiBoard {
    /// 正在跟的那一轮：（会话，用户那句话在聊天条目里的下标）。不在一轮里是 None。
    turn: Option<(Option<Id>, usize)>,
    /// 这一轮镜头第一次被 AI 切走之前的样子（讲完还原演示板用）。
    saved: Option<Shot>,
    /// 这一轮 AI 最近写到的那块板（卡的父框实例；根空间上的卡是 None）。
    went: Option<Id>,
    follow: bool,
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
    /// 这一轮 AI 正写着的那块板的框实例（演示板、子白板；根空间上是 None）：指点光圈只画在它上面。
    pub fn showing(&self) -> Option<Id> {
        self.turn.and(self.went)
    }

    /// 这一轮还在讲、用户停了跟随：白板上出"跟随"钮。
    pub fn paused(&self) -> bool {
        self.turn.is_some() && !self.follow
    }

    /// 用户在白板上动了手（滚轮、拖、点、键盘）：停跟这一轮剩下的部分。
    pub fn stop(&mut self) {
        self.follow = false;
    }

    pub fn resume(&mut self) {
        self.follow = self.turn.is_some();
    }

    /// 每帧（相机飞完一步、ai_motion 认完这一帧的变化之后）：跟 AI 写的卡、讲完还原。area 是白板露出来的那块（屏幕物理像素），
    /// written 是这一帧刚认出的 AI 新放、挪动的实例（ai_motion.rs `written`）。
    #[allow(clippy::too_many_arguments)]
    pub fn tick(&mut self, chat: &ChatPane, snap: &Snapshot, stage: &mut Stage, area: [f64; 4], written: &[Id], now: f64, theme: &kb_theme::Theme) {
        if chat.turn.is_none() {
            if self.turn.take().is_some()
                && let (Some(shot), Some(f)) = (self.saved.take(), self.went)
                && snap.instance(f).and_then(|i| snap.nodes.get(&i.node)).is_some_and(kb_domain::demo::is_demo)
                && stage.camera.here() == camera::sheet_of(snap, f)
            {
                stage.camera.restore(&shot, &mut stage.view, snap);
            }
            (self.saved, self.went) = (None, None);
            return;
        }
        let key = (chat.session.as_ref().map(|s| s.id), chat.entries.iter().rposition(|e| matches!(e, Entry::User(_))).unwrap_or(0));
        if self.turn != Some(key) {
            *self = AiBoard { turn: Some(key), follow: true, ..AiBoard::default() };
        }
        let Some(c) = stage.board.drawn() else { return };
        // 跟最后写的那张卡（框不算：框的位置跟着里面的卡现算，AI 摆卡时它跟着变）。
        let Some(inst) = written.iter().rev().filter_map(|&i| c.snap.instance(i)).find(|i| !board::is_frame(&c.snap, i)) else { return };
        self.went = inst.parent;
        if !self.follow {
            return;
        }
        if stage.camera.here() != camera::sheet_of(&c.snap, inst.id) {
            self.saved.get_or_insert_with(|| stage.camera.save(&stage.view));
            match inst.parent {
                Some(f) => return stage.camera.open(f, f64::from(theme.ai_demo.fill), area, &mut stage.view, c, now, theme),
                // 根空间上的卡：回主地图，下面照同一张纸平移。
                None => _ = stage.camera.close(&mut stage.view),
            }
        }
        let Some(&k) = c.spaces.at.get(&inst.id) else { return };
        let (pos, size) = camera::placed(c, k, stage.camera.here());
        let h = size.map(|v| v / 2.0);
        let (a, b) = (stage.view.to_screen([pos[0] - h[0], pos[1] - h[1]]), stage.view.to_screen([pos[0] + h[0], pos[1] + h[1]]));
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
