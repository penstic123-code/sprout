//! 叠在白板上的 kb-ui 层：一帧只有一个 kb-ui `Ui`，`run` 是画这一帧的唯一入口（动效开关、建 Ui、画、收尾）；
//! 各层的 z 序（下面的 `Layer` 常量，数大的在上；谁拿到指针由 kb-ui 的命中表定，只有 `Layer::BASE` 的地方归白板）；
//! 聊天栏、右上角工具条、顶部面包屑三层的摆放（窗口和整窗截图共用）；聊天栏盖住的宽度。

use std::sync::Arc;

use kb_domain::Snapshot;
use kb_scene::{Viewport, ui::Proposed};
use kb_theme::Theme;
use kb_ui::{Input, Layer, NavItem, Output, Ui, UiState};

use crate::{board_bar::{Bar, Tools}, chat::{ChatPane, Fields}, crumbs::{self, Crumbs}, page::{Opens, Row}};

/// 白板上的按钮：建议线的确认 / 拒绝、提议框的确认 / 拒绝、选区下方的调色盘。
pub const LINES: Layer = Layer(1);
/// 底部的手绘工具条。
pub const INK: Layer = Layer(2);
pub const CRUMBS: Layer = Layer(3);
/// 右上角的工具条（搜索、聚焦、树状图）。
pub const TOOLBAR: Layer = Layer(4);
pub const CHAT: Layer = Layer(5);
/// 最左的导航栏。
pub const NAV: Layer = Layer(6);

/// 这一帧 kb-ui 要的那几样。
pub struct Pass<'a> {
    pub theme: &'a Theme,
    pub input: &'a Input,
    pub dpr: f32,
    pub now: f64,
    pub reduced: bool,
}

/// 画这一帧的 kb-ui：draw 里按层从下往上摆（`Ui::layer`），收尾拿到合成好的绘制清单和全部事件。
pub fn run<R>(p: &Pass, st: &mut UiState, draw: impl FnOnce(&mut Ui) -> R) -> (R, Output) {
    st.set_reduced(p.reduced);
    let mut ui = Ui::new(p.theme, st, p.input, p.dpr, p.now);
    let r = draw(&mut ui);
    (r, ui.finish())
}

/// 导航栏的宽度（物理像素）。
pub fn nav_width(theme: &Theme, dpr: f64) -> f64 {
    theme.ui_style("sidebar", &[]).size[0] as f64 * dpr
}

/// 白板左边被盖住的宽度（物理像素）：导航栏加聊天栏；聊天栏收起时只剩导航栏。
pub fn side_width(theme: &Theme, folded: bool, dpr: f64) -> f64 {
    nav_width(theme, dpr) + if folded { 0.0 } else { theme.ui_style("chat", &[]).size[0] as f64 * dpr }
}

/// 导航栏的 id；点了第 i 项发 `Picked(NAV_ID, i)`，i 是页面表（`Cx::rows`）的第几行。
pub fn nav_id() -> kb_ui::Id {
    kb_ui::Id::new("nav")
}

/// 这一帧事件里点了页面表的哪一行。
pub fn nav_click(events: &[kb_ui::Event]) -> Option<usize> {
    events.iter().find_map(|e| match *e {
        kb_ui::Event::Picked(id, i) if id == nav_id() => Some(i),
        _ => None,
    })
}

/// 三层摆完交给 egui 和意图分发的东西。
pub struct Panels {
    pub fields: Fields,
    /// 搜索框里打字的位置（交给 egui）。
    pub query: kb_scene::draw::Rect,
    pub crumb_names: Vec<String>,
}

/// 面包屑、右上角工具条、聊天栏、导航栏，按 z 序从下往上摆进同一个 Ui。path：进了哪些框。rows、page：页面表和当前页面。
#[allow(clippy::too_many_arguments)]
pub fn panels(ui: &mut Ui, theme: &Theme, rows: &[Row], page: usize, pane: &mut ChatPane, bar: &mut Bar, tools: &Tools, crumbs_bar: &mut Crumbs, snap: &Arc<Snapshot>, view: &Viewport, path: &[kb_domain::Id], proposals: &[Proposed]) -> Panels {
    let dpr = view.dpr as f32;
    let win = [view.size[0] as f32, view.size[1] as f32];
    let side = side_width(theme, pane.folded, view.dpr) as f32;
    let crumb_names = crumbs::names(snap, path);
    ui.layer(CRUMBS, |ui| crumbs_bar.frame(ui, theme, &crumb_names, side, dpr));
    let query = ui.layer(TOOLBAR, |ui| bar.frame(ui, theme, win, dpr, tools));
    let fields = ui.layer(CHAT, |ui| pane.frame(ui, snap, theme, win, dpr, proposals));
    let items: Vec<NavItem> = rows.iter().map(|r| NavItem { name: r.name, icon: r.icon, current: matches!(r.opens, Opens::Page(i) if i == page), bottom: r.bottom }).collect();
    ui.layer(NAV, |ui| ui.nav(nav_id(), [0.0, 0.0, nav_width(theme, view.dpr) as f32, win[1]], &items));
    Panels { fields, query, crumb_names }
}
