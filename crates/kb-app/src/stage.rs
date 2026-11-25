//! 白板这一块的每帧步骤：白板、相机、视口、后台重建的裁剪缓存和正在画的那份；窗口、整窗截图、各组截图、bench 共用这一份。
//! 一帧的顺序：换上后台做好的缓存（`take_built`）→ 相机飞一步（`begin`）→ 画、按白板报的进出换坐标系、重建交后台（`draw`）。
//! 白板自己的 Ui（选中、拖动、悬停……）每个调用方不一样，由调用方在 `begin` 和 `draw` 之间自己造：
//! 拖动预览按相机飞完这一步的视口算，工具条也按飞完的当前空间取后台结果。

use std::sync::Arc;

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Ui, Viewport, board::Frame, cull::Cull};
use kb_theme::Theme;

use crate::{
    background::Latest,
    camera::{Camera, Shown},
};

pub struct Stage {
    pub board: Board,
    /// 进了哪些框、飞相机（camera.rs）；视口是当前空间的局部坐标。
    pub camera: Camera,
    pub view: Viewport,
    /// 裁剪缓存的后台重建（换级、换层、聚焦、新快照时，一万节点几十毫秒，不能落在一帧里）。
    cull: Latest<Cull>,
    /// 白板正在画的那份缓存（快照和嵌套空间下标一致）：相机换坐标系、找框都按它，不按界面手里可能更新的快照。
    shown: Option<Arc<Cull>>,
}

impl Stage {
    pub fn new(board: Board, view: Viewport) -> Self {
        Stage { board, camera: Camera::default(), view, cull: Latest::default(), shown: None }
    }

    /// 白板正在画的那份缓存（还没做好时是 None）。留着 Arc：调用方要一边借它一边改白板、相机。
    pub fn shown(&self) -> Option<&Arc<Cull>> {
        self.shown.as_ref()
    }

    /// 换上一份缓存（后台做好的，或截图当场建好的）；换下来的旧缓存送回后台释放。
    pub fn install(&mut self, c: Arc<Cull>) {
        // 新快照可能改了当前框的祖先（撤销、改挂）：路径按它重算。
        self.camera.sync(&c.snap);
        self.board.set_space(self.camera.here());
        self.shown = Some(c.clone());
        if let Some(old) = self.board.install(c) {
            self.cull.discard(old);
        }
    }

    /// 后台做好了新的缓存就换上。
    pub fn take_built(&mut self) {
        if let Some(c) = self.cull.take() {
            self.install(c);
        }
    }

    /// 画白板之前：动效开关，相机飞一步（到了就进框）。focus：树状图 / 聚焦临时摆的位置。
    pub fn begin(&mut self, focus: Shown, now: f64, reduced: bool, theme: &Theme) {
        self.camera.set_reduced_motion(reduced);
        self.board.set_reduced_motion(reduced);
        if let Some(c) = &self.shown {
            self.camera.tick(&mut self.view, c, &mut self.board, focus, now, theme);
        }
    }

    /// 画白板；按它报的进入 / 退出换坐标系（下一帧画面不动）；要重建的缓存交给后台线程。snap 是界面手里最新的快照。
    pub fn draw(&mut self, snap: &Arc<Snapshot>, theme: &Theme, ui: &Ui, focus: Shown, now: f64) -> Frame {
        let frame = self.board.frame(snap, &self.view, theme, ui, now);
        if let Some(c) = &self.shown {
            self.camera.follow(frame.enter, frame.exit, &mut self.view, c, &mut self.board, focus);
        }
        if let Some(job) = self.board.take_job() {
            self.cull.submit(move || job.run());
        }
        frame
    }

    /// 双击框：飞进去（area：露出来的白板，屏幕物理像素）。
    pub fn fly_in(&mut self, frame: Id, area: [f64; 4], focus: Shown, now: f64, theme: &Theme) {
        let Some(c) = &self.shown else { return };
        self.camera.fly_in(frame, &self.view, c, area, focus, now, theme);
    }

    /// 退到第 level 层（Esc、点面包屑）。
    pub fn fly_out(&mut self, level: usize, area: [f64; 4], focus: Shown, now: f64, theme: &Theme) {
        let Some(c) = &self.shown else { return };
        self.camera.fly_out(level, &mut self.view, c, &mut self.board, area, focus, now, theme);
    }
}

/// 打开时的视口：设置里的起始缩放，对准 `focus::home`。
pub fn start_view(theme: &Theme, snap: &Snapshot, dpr: f64, size: [f64; 2]) -> Viewport {
    let mut view = Viewport { pan: [0.0, 0.0], zoom: theme.view.zoom_start, dpr, size };
    view.center_on(crate::focus::home(snap));
    view
}
