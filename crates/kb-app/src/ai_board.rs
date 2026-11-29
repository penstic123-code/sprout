//! 白板这边的 AI 演示（design/ai-demo.md「镜头跟随」「指点」「目标白板」）：只管镜头的状态和规则，画在 ai_board_view.rs。
//! - 镜头：这一轮第一次出现步骤块（目标板有了）时记下当前镜头、切到那块板：框走 camera.rs `open`（演示板单独打开，地图上的子白板飞过去），
//!   根空间的白板（主白板、别的区域）回根空间对准它（nav.rs `fit_region`；已经看着它就不动）。
//!   这一轮结束：演示板还原到开讲前（用户自己离开了那块板就不拽回去）；普通白板留在那里，板上那条「AI 改了 N 张」要人看。
//! - 跟随：板里每来一张新卡，还在白板露出来的那块里就不动；出了边才平移一次，只移到刚好看得见，不缩放。
//!   这一轮镜头只归一个主人：用户在白板上的任何输入、点聊天里的步骤片（nav.rs `show_step`）都停跟这一轮剩下的部分（`stop`），"跟随"钮接着跟（`resume`）。
//! 「AI 改了 N 张」存在聊天栏（`ChatPane::changed`，回复到的时候开着别的页也不丢），落卡挪卡的动画在 ai_motion.rs。
//! 步骤、指点、卡角小号都从聊天里的步骤块现算，不另存。

use std::collections::HashSet;

use kb_domain::{board::{self, Space}, Id, Snapshot};

use crate::{
    camera::Shot,
    chat::{ChatPane, Entry},
    stage::Stage,
};

#[derive(Default)]
pub struct AiBoard {
    /// 已经切过镜头的那一轮：（会话，用户那句话在聊天条目里的下标）。
    turn: Option<(Option<Id>, usize)>,
    /// 开讲前的镜头和这一轮的目标板落在哪个空间。
    saved: Option<(Shot, Space)>,
    follow: bool,
    /// 板里已经见过的实例：新来的才考虑跟。
    seen: HashSet<Id>,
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
    /// 正在跟着讲的那块板的框实例（演示板、子白板）：这一轮还在讲、镜头切过去了。根空间的白板没有框，是 None。
    pub fn showing(&self) -> Option<Id> {
        self.saved.as_ref().and_then(|(_, s)| s.parent())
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

    /// 每帧（相机飞完一步之后）：开讲切镜头、讲完还原、跟新卡。area 是白板露出来的那块（屏幕物理像素）。
    #[allow(clippy::too_many_arguments)]
    pub fn tick(&mut self, chat: &ChatPane, snap: &Snapshot, stage: &mut Stage, area: [f64; 4], geometry: kb_layout::space::Geometry, now: f64, theme: &kb_theme::Theme) {
        let running = chat.turn.is_some();
        let key = (chat.session.as_ref().map(|s| s.id), chat.entries.iter().rposition(|e| matches!(e, Entry::User(_))).unwrap_or(0));
        if running && self.turn != Some(key)
            && let Some((b, _)) = this_turn(chat)
            && let Some((space, _)) = board::space(snap, b)
            && let Some(c) = stage.board.drawn()
            && space.parent().is_none_or(|f| c.spaces.at.contains_key(&f))
        {
            self.turn = Some(key);
            self.saved = Some((stage.camera.save(&stage.view), space));
            self.follow = true;
            self.seen = inside(snap, space).collect();
            match space {
                // 开着的就是这块单独的板时不重摆镜头。
                Space::Frame { frame, .. } if stage.camera.here() != Some(frame) => stage.camera.open(frame, f64::from(theme.ai_demo.fill), area, &mut stage.view, c, now, theme),
                Space::Root(region) if stage.camera.here().is_some() || crate::nav::region_here(snap, stage, area[0]) != Some(region) => {
                    crate::nav::fit_region(stage, snap, theme, geometry, region, area[0]);
                }
                _ => {}
            }
        }
        let Some((shot, space)) = self.saved.clone() else { return };
        // 这块板此刻是不是还在当前空间里（单独打开的板：开着它；主地图上的：在地图上）。
        let sheet = space.parent().and_then(|f| crate::camera::sheet_of(snap, f));
        let on = |cam: &crate::camera::Camera| cam.here() == sheet;
        if !running {
            // 讲完：演示板还在看着就回到开讲前的镜头（用户自己走开了就不拽回去）；普通白板留着（板上那条「AI 改了 N 张」要人看）。
            let demo = space.parent().and_then(|f| snap.instance(f)).is_some_and(|f| snap.nodes.get(&f.node).is_some_and(kb_domain::demo::is_demo));
            if demo && on(&stage.camera) {
                stage.camera.restore(&shot, &mut stage.view, snap);
            }
            self.saved = None;
            return;
        }
        let new: Vec<Id> = inside(snap, space).filter(|i| !self.seen.contains(i)).collect();
        self.seen.extend(&new);
        let (Some(&last), true, Some(c)) = (new.last(), self.follow && on(&stage.camera), stage.board.drawn()) else { return };
        let Some(&k) = c.spaces.at.get(&last) else { return };
        let (pos, size) = crate::camera::placed(c, k, stage.camera.here());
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

/// 这块板上直接摆着的实例（框里：框的子项；根空间的白板：那块区域根上的）。
fn inside(snap: &Snapshot, space: Space) -> impl Iterator<Item = Id> + '_ {
    snap.instances.iter().filter(move |i| i.region == space.region() && i.parent == space.parent()).map(|i| i.id)
}
