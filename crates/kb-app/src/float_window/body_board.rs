//! 浮窗里的白板：一块独立 `Stage`（`here = Some(frame)` 只画该框内容；老库 Region 读书白板按区域过滤快照，不画整张根空间）。
//! 准备内容图元、首次对准镜头、画布拖拽平移、滚轮缩放；窗口外壳在 chrome.rs。

use std::{collections::HashSet, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Viewport, board::Frame, draw::Rect, ui::Ui as BoardUi};
use kb_theme::Theme;
use kb_ui::geom::contains;

use super::{
    In,
    win::{Content, FloatWin, RegionSnap},
};
use crate::stage::Stage;

/// 这一帧白板内容。
pub(super) struct Drawn {
    /// 画出来的帧（没有要显示的板时为空）。
    pub frame: Option<Frame>,
    /// 此刻的视图（演示窗的点格底纹跟着它走）。
    pub view: Viewport,
    /// 还在飞镜头、动画或没对准。
    pub animating: bool,
}

/// 准备这一帧的白板内容。`grip` 是右下角抓手矩形（指针按在抓手上不平移）。
pub(super) fn draw(w: &mut FloatWin, f: &In, canvas: Rect, grip: Rect, active: bool, picker_open: bool) -> Drawn {
    let d = f.dpr;
    let (frame_id, book_region) = w.board_target(f.snap);
    let locate = match w.content {
        Content::Locate { inst } if f.snap.instance(inst).is_some() => Some(inst),
        _ => None,
    };
    let show_key = frame_id.or(book_region).or(locate);
    let cw = (canvas[2] - canvas[0]).max(1.0) as f64;
    let ch = (canvas[3] - canvas[1]).max(1.0) as f64;
    let stage = w.stage.get_or_insert_with(|| {
        // 和主窗口同一套：缓存在后台重建，做好了叫窗口醒来（不落在界面线程上）。
        let view = Viewport { pan: [0.0, 0.0], zoom: 1.0, size: [cw, ch], dpr: d as f64 };
        let board = crate::window::with_aspect(Board::new(f.space_cfg), f.root.map(std::path::Path::to_path_buf));
        match f.window {
            Some(win) => {
                let win = win.clone();
                Stage::new(board.background(), view).with_wake(move || win.request_redraw())
            }
            None => Stage::new(board, view),
        }
    });
    stage.view.size = [cw, ch];
    stage.view.dpr = d as f64;
    stage.take_built();

    // 老库 Region 读书白板：按该区域过滤快照，绝不把整张根空间画进来。
    let draw_snap: Arc<Snapshot> = if let Some(rid) = book_region {
        if w.region_snap.as_ref().is_none_or(|rs| rs.region != rid || rs.rev != f.snap.rev) {
            w.region_snap = Some(RegionSnap { region: rid, rev: f.snap.rev, snap: Arc::new(crate::region_crop::crop(f.snap, rid)) });
        }
        w.region_snap.as_ref().expect("刚建好").snap.clone()
    } else {
        w.region_snap = None;
        f.snap.clone()
    };

    if show_key != w.opened_key {
        if let Some(fid) = frame_id {
            if let Some(c) = stage.board.drawn()
                && stage.camera.open_here(fid, f64::from(f.theme.ai_demo.fill), [0.0, 0.0, cw, ch], &mut stage.view, c)
            {
                w.opened_key = Some(fid);
            }
        } else if let Some(rid) = book_region {
            if let Some(c) = stage.board.drawn() {
                stage.camera.home();
                stage.camera.fit_region(rid, &stage.view, c, [0.0, 0.0, cw, ch], f.now, f.theme);
                w.opened_key = Some(rid);
            }
        } else if let Some(inst) = locate {
            if let Some(c) = stage.board.drawn()
                && stage.camera.show(inst, f.theme.view.reading, [0.0, 0.0, cw, ch], &mut stage.view, c, f.theme)
            {
                w.opened_key = Some(inst);
            }
        } else {
            w.opened_key = None;
        }
    }

    // 画布拖拽平移
    if !f.input.down || !active || w.resizing.is_some() || w.moving.is_some() || w.keeping {
        w.panning = None;
    } else if !picker_open
        && let Some(p) = f.input.pointer
        && contains(canvas, p)
        && (w.fullscreen || !contains(grip, p))
    {
        let p64 = [p[0] as f64, p[1] as f64];
        // 视口的 pan 是世界原点在屏幕上的位置（屏幕像素），跟手平移就是加上指针挪的屏幕像素，和主白板同一条规则。
        if let Some(prev) = w.panning {
            stage.view.pan[0] += p64[0] - prev[0];
            stage.view.pan[1] += p64[1] - prev[1];
        }
        w.panning = Some(p64);
    }

    stage.begin(f.now, f.reduced);
    let selected: HashSet<Id> = locate.into_iter().collect();
    let board_ui = BoardUi {
        selected: &selected,
        cursor: f.input.pointer.filter(|&p| active && contains(canvas, p) && !picker_open).map(|p| [p[0] - canvas[0], p[1] - canvas[1]]),
        ..Default::default()
    };
    let frame = show_key.map(|_| stage.draw(&draw_snap, f.theme, &board_ui, f.now));
    // 白板缓存还在后台建时不轮询：做好了会叫窗口醒来（with_wake）。
    let animating = (show_key != w.opened_key && stage.board.drawn().is_some()) || frame.as_ref().is_some_and(|x| x.animating) || stage.camera.flying();
    Drawn { frame, view: stage.view, animating }
}

/// 滚轮缩放：以指针为锚点，缩放比例夹在主题的视图范围里。
pub(super) fn wheel(stage: &mut Stage, canvas: Rect, pointer: [f64; 2], delta_y: f64, theme: &Theme) {
    let local = [pointer[0] - canvas[0] as f64, pointer[1] - canvas[1] as f64];
    let k = (delta_y * theme.view.wheel).exp();
    let next = (stage.view.zoom * k).clamp(theme.view.zoom_min, theme.view.zoom_max);
    let at = stage.view.to_world(local);
    stage.view.zoom = next;
    let after = stage.view.to_world(local);
    stage.view.pan[0] += at[0] - after[0];
    stage.view.pan[1] += at[1] - after[1];
}
