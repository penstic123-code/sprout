//! 窗口每帧的共用步骤（window.rs 的 redraw 和整窗截图 full_shots.rs 都调这里，不各抄一份）：
//! 画白板前（收预览、相机飞一步、工具条取后台结果）、白板画完后（按白板报的进出换坐标系）、
//! 聊天栏 / 工具条 / 面包屑三块 kb-ui 的摆放；外加聊天栏宽度和起始视口两条规则。
//! 白板自己的 Ui（选中、拖动、悬停……）每个调用方不一样，由调用方在两段之间自己造、自己调 `Board::frame`。

use std::sync::Arc;

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Viewport, cull::{Cull, Job}, space::Config, ui::Proposed};
use kb_theme::Theme;
use kb_ui::{Input, Output, Ui};

use crate::{board_bar::Bar, camera::Camera, chat::{ChatPane, Fields}, crumbs::{self, Crumbs}};

/// 一帧里会动的那几块（窗口里是 Live 和 App 的各个字段，借出来）。
pub struct Rig<'a> {
    pub board: &'a mut Board,
    pub camera: &'a mut Camera,
    pub view: &'a mut Viewport,
    pub bar: &'a mut Bar,
    pub crumbs: &'a mut Crumbs,
    pub pane: &'a mut ChatPane,
}

/// 聊天栏此刻盖住的宽度（物理像素）；收起时为 0。
pub fn side_width(theme: &Theme, folded: bool, dpr: f64) -> f64 {
    if folded { 0.0 } else { theme.ui_style("chat", &[]).size[0] as f64 * dpr }
}

/// 打开时的视口：设置里的起始缩放，对准 `focus::home`。
pub fn start_view(theme: &Theme, snap: &Snapshot, dpr: f64, size: [f64; 2]) -> Viewport {
    let mut view = Viewport { pan: [0.0, 0.0], zoom: theme.view.zoom_start, dpr, size };
    view.center_on(crate::focus::home(snap));
    view
}

/// 画白板之前：收后台画好的预览，相机飞一步（shown = 白板正在画的那份缓存），工具条取后台排好的一圈 / 树状图。
/// snap 是界面手里最新的快照；config 是 `[space]`。
pub fn before(r: &mut Rig, shown: Option<&Arc<Cull>>, snap: &Arc<Snapshot>, config: Config, theme: &Theme, now: f64, reduced: bool) {
    r.pane.previews.poll();
    r.pane.previews.set_space(config);
    r.camera.set_reduced_motion(reduced);
    r.board.set_reduced_motion(reduced);
    if let Some(c) = shown {
        r.camera.tick(r.view, &c.snap, &c.spaces, r.board, r.bar.shown(), now, theme);
    }
    r.bar.poll(snap, theme, (r.board.space(), config));
}

/// 白板画完之后：按它报的进入 / 退出换坐标系；返回要后台跑的缓存重建（调用方送去后台线程）。
pub fn after(r: &mut Rig, shown: Option<&Arc<Cull>>, enter: Option<Id>, exit: bool) -> Option<Job> {
    if let Some(c) = shown {
        r.camera.follow(enter, exit, r.view, &c.snap, &c.spaces, r.board, r.bar.shown());
    }
    r.board.take_job()
}

/// 三块 kb-ui 画完的结果。
pub struct Panels {
    pub out: Output,
    pub fields: Fields,
    pub bar_out: Output,
    /// 搜索框里打字的位置（交给 egui）。
    pub query: kb_scene::draw::Rect,
    pub crumb_out: Output,
    pub crumb_names: Vec<String>,
}

/// 聊天栏、右上角工具条、顶部面包屑：各用自己的 kb-ui 状态，互不干扰。
pub fn panels(r: &mut Rig, snap: &Arc<Snapshot>, theme: &Theme, input: &Input, now: f64, can_focus: bool, proposals: &[Proposed], reduced: bool) -> Panels {
    let dpr = r.view.dpr as f32;
    let win = [r.view.size[0] as f32, r.view.size[1] as f32];
    let side = side_width(theme, r.pane.folded, r.view.dpr) as f32;

    let mut st = std::mem::take(&mut r.pane.ui);
    st.set_reduced(reduced);
    let mut ui = Ui::new(theme, &mut st, input, dpr, now);
    let fields = r.pane.frame(&mut ui, snap, theme, win, dpr, proposals);
    let out = ui.finish();
    r.pane.ui = st;

    let mut st = std::mem::take(&mut r.bar.ui);
    st.set_reduced(reduced);
    let mut ui = Ui::new(theme, &mut st, input, dpr, now);
    let query = r.bar.frame(&mut ui, theme, win, dpr, can_focus);
    let bar_out = ui.finish();
    r.bar.ui = st;

    let crumb_names = crumbs::names(snap, r.camera.path());
    let mut st = std::mem::take(&mut r.crumbs.ui);
    st.set_reduced(reduced);
    let mut ui = Ui::new(theme, &mut st, input, dpr, now);
    r.crumbs.frame(&mut ui, theme, &crumb_names, side, dpr);
    let crumb_out = ui.finish();
    r.crumbs.ui = st;

    Panels { out, fields, bar_out, query, crumb_out, crumb_names }
}
