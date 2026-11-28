//! 白板这一块的每帧步骤：白板、相机、视口、后台重建的裁剪缓存和正在画的那份；窗口、整窗截图、各组截图、bench 共用这一份。
//! 一帧的顺序：换上后台做好的缓存（`take_built`）→ 相机飞一步（`begin`）→ 画、按白板报的进出换坐标系、重建交后台（`draw`）。
//! 当前空间只有相机路径一份（`Camera::here`），每帧画时交给白板；正在画的缓存只有白板手里一份（`Board::drawn`）。
//! 白板自己的 Ui（选中、拖动、悬停……）每个调用方不一样，由调用方在 `begin` 和 `draw` 之间自己造：
//! 拖动预览按相机飞完这一步的视口算，工具条也按飞完的当前空间取后台结果。
//! 子白板的交叉淡化（subboard.rs）要换层前最后一帧的白板：窗口每帧画完把整份图元交回 `keep`（不复制）；不交回的调用方（截图、bench）就没有淡化。

use std::sync::Arc;

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, DrawList, Ui, Viewport, board::Frame, cull::Cull, draw::Prim};
use kb_theme::Theme;

use crate::{
    background::Latest,
    camera::{Camera, Shown},
    subboard::CrossFade,
};

pub struct Stage {
    pub board: Board,
    /// 进了哪些框、飞相机（camera.rs）；视口是当前空间的局部坐标。
    pub camera: Camera,
    pub view: Viewport,
    /// 裁剪缓存的后台重建（换级、换层、聚焦、新快照时，一万节点几十毫秒，不能落在一帧里）。
    /// 做好的缓存交给白板，相机换坐标系、找框都按白板正在画的那份（`Board::drawn`），不按界面手里可能更新的快照。
    cull: Latest<Cull>,
    /// 后台缓存算好后唤醒窗口重画的回调（避免界面线程满帧轮询）。
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    /// 上一帧画出来的白板图元（`keep` 交回的）、这一帧白板占交出去那份的前多少项、正在走的交叉淡化。
    last: Vec<Prim>,
    board_len: usize,
    fade: Option<CrossFade>,
    reduced: bool,
}

impl Stage {
    pub fn new(board: Board, view: Viewport) -> Self {
        Stage { board, camera: Camera::default(), view, cull: Latest::default(), wake: None, last: Vec::new(), board_len: 0, fade: None, reduced: false }
    }

    pub fn with_wake(mut self, wake: impl Fn() + Send + Sync + 'static) -> Self {
        self.wake = Some(Arc::new(wake));
        self
    }

    /// 换上一份缓存（后台做好的，或截图当场建好的）；换下来的旧缓存送回后台释放。
    pub fn install(&mut self, c: Arc<Cull>) {
        // 新快照可能改了当前框的祖先（撤销、改挂）：路径按它重算。
        self.camera.sync(&c.snap);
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
    pub fn begin(&mut self, focus: Shown, now: f64, reduced: bool) {
        self.reduced = reduced;
        self.camera.set_reduced_motion(reduced);
        self.board.set_reduced_motion(reduced);
        if let Some(c) = self.board.drawn() {
            self.camera.tick(&mut self.view, c, focus, now);
        }
    }

    /// 画白板；按它报的进入 / 退出换坐标系（下一帧画面不动）；要重建的缓存交给后台线程。snap 是界面手里最新的快照。
    /// 相机刚换了一层（双击、Esc、面包屑）且有上一帧的白板：交叉淡化，这几百毫秒里交出去的是旧新两块叠在一起。
    pub fn draw(&mut self, snap: &Arc<Snapshot>, theme: &Theme, ui: &Ui, focus: Shown, now: f64) -> Frame {
        let mut frame = self.board.frame(snap, &self.view, self.camera.here(), theme, ui, now);
        if let Some(c) = self.board.drawn() {
            self.camera.follow(frame.enter, frame.exit, &mut self.view, c, focus);
        }
        if let Some(job) = self.board.take_job() {
            match self.wake.clone() {
                Some(wake) => self.cull.submit_waking(move || job.run(), move || wake()),
                None => self.cull.submit(move || job.run()),
            }
        }
        if let Some((dir, at)) = self.camera.take_switch()
            && !self.last.is_empty()
        {
            self.fade = Some(CrossFade::new(std::mem::take(&mut self.last), dir, at.map(|v| v as f32), theme.camera.push));
        }
        self.board_len = frame.list.items.len();
        if let Some(f) = self.fade.as_mut() {
            frame.list.items = f.wrap(&mut frame.list.items, now, self.reduced, theme);
            frame.animating = true;
        }
        frame
    }

    /// 画完交回这一帧交出去的整份（白板加上叠在上面的界面）：留下白板那段，换层时交叉淡化用。
    pub fn keep(&mut self, list: DrawList) {
        let mut items = list.items;
        match self.fade.as_mut() {
            Some(f) => {
                if !f.restore(items) {
                    self.fade = None;
                }
            }
            None => {
                items.truncate(self.board_len);
                let old = std::mem::replace(&mut self.last, items);
                if !old.is_empty() {
                    self.cull.discard(old);
                }
            }
        }
    }

    /// 双击框：飞进去（area：露出来的白板，屏幕物理像素）。
    pub fn fly_in(&mut self, frame: Id, area: [f64; 4], focus: Shown, now: f64, theme: &Theme) {
        let Some(c) = self.board.drawn() else { return };
        self.camera.fly_in(frame, &self.view, c, area, focus, now, theme);
    }

    /// 退到第 level 层（Esc、点面包屑）。
    pub fn fly_out(&mut self, level: usize, area: [f64; 4], focus: Shown, now: f64, theme: &Theme) {
        let Some(c) = self.board.drawn() else { return };
        self.camera.fly_out(level, &mut self.view, c, area, focus, now, theme);
    }
}

/// 打开时的视口：设置里的起始缩放，对准 `focus::home`。
pub fn start_view(theme: &Theme, snap: &Snapshot, dpr: f64, size: [f64; 2]) -> Viewport {
    let mut view = Viewport { pan: [0.0, 0.0], zoom: theme.view.zoom_start, dpr, size };
    view.center_on(crate::focus::home(snap));
    view
}
