//! 叠在白板上的 kb-ui 层：每层一份自己的 kb-ui 状态，`run_layer` 是画一层的唯一入口（取出状态、动效开关、画、收尾、放回）；
//! 聊天栏、右上角工具条、顶部面包屑三层的摆放（窗口和整窗截图共用）；聊天栏盖住的宽度。

use std::sync::Arc;

use kb_domain::Snapshot;
use kb_scene::{DrawList, Viewport, ui::Proposed};
use kb_theme::Theme;
use kb_ui::{Input, Output, Ui, UiState};

use crate::{board_bar::Bar, chat::{ChatPane, Fields}, crumbs::{self, Crumbs}};

/// 一帧里每层都一样的那几样。
pub struct Pass<'a> {
    pub theme: &'a Theme,
    pub input: &'a Input,
    pub dpr: f32,
    pub now: f64,
    pub reduced: bool,
}

/// 画一层：状态先从 owner 里取出来（画的时候 owner 还要整个借给 draw），画完收尾、放回。
pub fn run_layer<T, R>(p: &Pass, owner: &mut T, state: fn(&mut T) -> &mut UiState, draw: impl FnOnce(&mut T, &mut Ui) -> R) -> (R, Output) {
    let mut st = std::mem::take(state(owner));
    st.set_reduced(p.reduced);
    let mut ui = Ui::new(p.theme, &mut st, p.input, p.dpr, p.now);
    let r = draw(owner, &mut ui);
    let out = ui.finish();
    *state(owner) = st;
    (r, out)
}

/// 把一层画好的东西挪到合成的清单后面（挪走，不逐项复制：每帧都做）。
pub fn stack(list: &mut DrawList, out: &mut Output) {
    list.items.append(&mut out.list.items);
}

/// 聊天栏此刻盖住的宽度（物理像素）；收起时为 0。
pub fn side_width(theme: &Theme, folded: bool, dpr: f64) -> f64 {
    if folded { 0.0 } else { theme.ui_style("chat", &[]).size[0] as f64 * dpr }
}

/// 三层画完的结果。
pub struct Panels {
    pub out: Output,
    pub fields: Fields,
    pub bar_out: Output,
    /// 搜索框里打字的位置（交给 egui）。
    pub query: kb_scene::draw::Rect,
    pub crumb_out: Output,
    pub crumb_names: Vec<String>,
}

/// 聊天栏、右上角工具条、顶部面包屑：各用自己的 kb-ui 状态，互不干扰。path：进了哪些框。
#[allow(clippy::too_many_arguments)]
pub fn panels(p: &Pass, pane: &mut ChatPane, bar: &mut Bar, crumbs_bar: &mut Crumbs, snap: &Arc<Snapshot>, view: &Viewport, path: &[kb_domain::Id], can_focus: bool, proposals: &[Proposed]) -> Panels {
    let (theme, dpr) = (p.theme, p.dpr);
    let win = [view.size[0] as f32, view.size[1] as f32];
    let side = side_width(theme, pane.folded, view.dpr) as f32;
    let (fields, out) = run_layer(p, pane, |o| &mut o.ui, |pane, ui| pane.frame(ui, snap, theme, win, dpr, proposals));
    let (query, bar_out) = run_layer(p, bar, |o| &mut o.ui, |bar, ui| bar.frame(ui, theme, win, dpr, can_focus));
    let crumb_names = crumbs::names(snap, path);
    let ((), crumb_out) = run_layer(p, crumbs_bar, |o| &mut o.ui, |c, ui| c.frame(ui, theme, &crumb_names, side, dpr));
    Panels { out, fields, bar_out, query, crumb_out, crumb_names }
}
