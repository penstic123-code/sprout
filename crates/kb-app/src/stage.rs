//! 白板这一块的每帧步骤：白板、相机、视口、后台重建的裁剪缓存和正在画的那份；窗口、整窗截图、各组截图、bench 共用这一份。
//! 一帧的顺序：换上后台做好的缓存（`take_built`）→ 相机飞一步（`begin`）→ 画、重建交后台（`draw`）。
//! 当前空间只有相机一份（`Camera::here`），每帧画时交给白板；正在画的缓存只有白板手里一份（`Board::drawn`）。
//! 白板自己的 Ui（选中、拖动、悬停……）每个调用方不一样，由调用方在 `begin` 和 `draw` 之间自己造：
//! 拖动预览按相机飞完这一步的视口算，工具条也按飞完的当前空间取后台结果。

use std::sync::Arc;

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Ui, Viewport, board::Frame, cull::Cull};
use kb_theme::Theme;

use crate::{background::Latest, camera::Camera};

pub struct Stage {
    pub board: Board,
    /// 开着哪块单独的板、飞相机（camera.rs）；视口是当前空间的坐标。
    pub camera: Camera,
    pub view: Viewport,
    /// 裁剪缓存的后台重建（换级、聚焦、新快照时，一万节点几十毫秒，不能落在一帧里）。
    /// 做好的缓存交给白板，相机找框按白板正在画的那份（`Board::drawn`），不按界面手里可能更新的快照。
    cull: Latest<Cull>,
    /// 后台缓存算好后唤醒窗口重画的回调（避免界面线程满帧轮询）。
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Stage {
    pub fn new(board: Board, view: Viewport) -> Self {
        Stage { board, camera: Camera::default(), view, cull: Latest::default(), wake: None }
    }

    pub fn with_wake(mut self, wake: impl Fn() + Send + Sync + 'static) -> Self {
        self.wake = Some(Arc::new(wake));
        self
    }

    /// 换上一份缓存（后台做好的，或截图当场建好的）；换下来的旧缓存送回后台释放。
    pub fn install(&mut self, c: Arc<Cull>) {
        // 新快照里单独打开的板可能没了（删掉、撤销）：回地图。
        self.camera.sync(&c.snap, &mut self.view);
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

    /// 画白板之前：动效开关，相机飞一步。
    pub fn begin(&mut self, now: f64, reduced: bool) {
        self.camera.set_reduced_motion(reduced);
        self.board.set_reduced_motion(reduced);
        self.camera.tick(&mut self.view, now);
    }

    /// 画白板；要重建的缓存交给后台线程。snap 是界面手里最新的快照。
    pub fn draw(&mut self, snap: &Arc<Snapshot>, theme: &Theme, ui: &Ui, now: f64) -> Frame {
        let frame = self.board.frame(snap, &self.view, self.camera.here(), theme, ui, now);
        if let Some(job) = self.board.take_job() {
            match self.wake.clone() {
                Some(wake) => self.cull.submit_waking(move || job.run(), move || wake()),
                None => self.cull.submit(move || job.run()),
            }
        }
        frame
    }

    /// 飞到框（点区域名、双击区域空地、点位置栏；area：露出来的白板，屏幕物理像素）。
    pub fn fit(&mut self, frame: Id, area: [f64; 4], now: f64, theme: &Theme) {
        let Some(c) = self.board.drawn() else { return };
        self.camera.fit(frame, &self.view, c, area, now, theme);
    }
}

/// 打开时的视口：设置里的起始缩放，对准 `focus::home`。
pub fn start_view(theme: &Theme, snap: &Snapshot, dpr: f64, size: [f64; 2]) -> Viewport {
    let mut view = Viewport { pan: [0.0, 0.0], zoom: theme.view.zoom_start, dpr, size };
    view.center_on(crate::focus::home(snap));
    view
}
