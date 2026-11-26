//! 叠在页面上的 kb-ui 层：一帧只有一个 kb-ui `Ui`，`run` 是画这一帧的唯一入口（动效开关、建 Ui、画页面、画导航、收尾）；
//! 各层的 z 序（下面的 `Layer` 常量，数大的在上；谁拿到指针由 kb-ui 的命中表定，只有 `Layer::BASE` 的地方归白板）；
//! 外壳的摆放：每层一个函数（`nav_strip` 顶部导航那一条、`chat_panel` 聊天面板、`chat_fab` 收起后的圆钮、`toolbar` 白板底部的工具条），输入窗口大小和主题段，输出矩形；
//! 白板露出来的那块（`board_area`：聊天面板右边、导航条下面）由它们推出来。聊天栏、右上角工具条、顶部面包屑三层按 z 序摆（窗口和整窗截图共用）。

use std::sync::Arc;

use kb_domain::Snapshot;
use kb_scene::{Viewport, draw::Rect};
use kb_theme::Theme;
use kb_ui::{Icon, Input, Layer, NavItem, Output, Ui, UiState};

use crate::{board_bar::{Bar, Tools}, board_status, chat::{ChatPane, Fields}, crumbs::{self, Crumbs}, page::Nav, search::Search, search_overlay};

/// 白板上的按钮：建议线的确认 / 拒绝、提议框的确认 / 拒绝、选中物上方的浮条。
pub const LINES: Layer = Layer(1);
/// 白板底部的工具条（toolbar.rs，连同它弹出的画笔小纸、"⋯"菜单）。
pub const INK: Layer = Layer(2);
pub const CRUMBS: Layer = Layer(3);
/// 白板的右键菜单：盖在浮条、底部工具条上面（和右上角工具条同一格高度，两者不重叠）。
pub const MENU: Layer = TOOLBAR;
/// 右上角的工具条（搜索、聚焦、树状图）。
pub const TOOLBAR: Layer = Layer(4);
/// 闪卡页（recall_page/）：和编辑页一样只盖白板露出来的那块（白板上的各层都在它下面），不和聊天面板、导航重叠。
pub const RECALL: Layer = Layer(5);
/// 设置页（settings_page/）：和闪卡页同一格（两者同时只开一个），只盖白板露出来的那块。
pub const SETTINGS: Layer = RECALL;
/// 自建页面（主页，user_page/）：同闪卡页只盖白板露出来的那块；两者不会同时开，共用这一档高度。
pub const USER_PAGE: Layer = Layer(5);
/// 收集盒页（inbox_page/）：也在这一格（闪卡、设置、收集盒同时只开一个）。
pub const INBOX: Layer = RECALL;
/// 目录 + 卡片流页（list_page/）：也在这一格（同时只开一个）。
pub const LIST: Layer = RECALL;
/// 白板托盘（tray.rs）：只在白板上开（盖住白板的页开着时不出），所以和闪卡页、设置页同一格。
pub const TRAY: Layer = RECALL;
/// 聚焦看（focus_view.rs）：墨色罩和放大的卡只盖白板露出来的那块，白板上的各层都在它下面；只在白板上开，和托盘同一格。
pub const FOCUS: Layer = RECALL;
/// 沉浸编辑页（page_view.rs）：桌面盖住整窗，白板、闪卡页和它们的控件都在下面；开着时不画导航，聊天叫出来时在它上面一层。
pub const PAGE: Layer = Layer(6);
pub const CHAT: Layer = Layer(7);
/// 顶部导航。
pub const NAV: Layer = Layer(8);
/// 搜索浮层：蒙层盖住包括导航在内的整窗。
pub const SEARCH: Layer = Layer(9);
/// 拖文件进窗的蒙层（drop_overlay.rs）：整窗，比搜索还高（拖着文件时搜索不会开着）。
pub const DROP: Layer = Layer(10);

/// 这一帧 kb-ui 要的那几样。
pub struct Pass<'a> {
    pub theme: &'a Theme,
    pub input: &'a Input,
    pub dpr: f32,
    pub now: f64,
    pub reduced: bool,
    /// 窗口大小（物理像素）：导航按它定宽。
    pub win: [f32; 2],
    /// 搜索浮层开着时的状态；None 不画。
    pub search: Option<&'a Search>,
    /// 沉浸编辑页开着：导航退下。
    pub zen: bool,
}

/// 画这一帧的 kb-ui：draw 里按层从下往上摆（`Ui::layer`），最后外壳的导航压在最上面（沉浸时不画），收尾拿到合成好的绘制清单和全部事件。
pub fn run<R>(p: &Pass, st: &mut UiState, nav: &mut Nav, draw: impl FnOnce(&mut Ui) -> R) -> (R, Output) {
    st.set_reduced(p.reduced);
    let mut ui = Ui::new(p.theme, st, p.input, p.dpr, p.now);
    let r = draw(&mut ui);
    let items: Vec<NavItem> = nav.rows.iter().enumerate().map(|(i, r)| NavItem { name: r.name, icon: r.icon, current: i == nav.current, corner: r.corner }).collect();
    if !p.zen {
        ui.layer(NAV, |ui| {
            ui.navbar(nav_id(), nav_strip(p.theme, p.win, p.dpr), &items, &mut nav.measure);
            let (icon, text) = logo(p.theme, p.win, p.dpr);
            ui.icon_as(icon, Icon::Sprout, "logo_icon");
            ui.label(text, "brain.", "logo");
        });
    }
    if let Some(s) = p.search {
        ui.layer(SEARCH, |ui| search_overlay::frame(ui, p, s));
    }
    (r, ui.finish())
}

/// 顶部导航那一条（物理像素）：窗口顶上整宽，高取 `[ui.nav_strip]`；胶囊、圆钮在条里怎么排归 kb-ui navbar。
pub fn nav_strip(theme: &Theme, win: [f32; 2], dpr: f32) -> Rect {
    [0.0, 0.0, win[0], theme.ui_style("nav_strip", &[]).size[1] * dpr]
}

/// 左上 logo（物理像素）：（芽的框，字框）。在导航那一条的左端、垂直居中，左边离窗口 `[ui.nav_strip]` size[0]（和右上圆钮离右边一样）；字紧跟芽。
pub fn logo(theme: &Theme, win: [f32; 2], dpr: f32) -> (Rect, Rect) {
    let (s, i) = (theme.ui_style("logo", &[]), theme.ui_style("logo_icon", &[]));
    let inset = theme.ui_style("nav_strip", &[]).size[0] * dpr;
    let (strip, side, gap) = (nav_strip(theme, win, dpr), i.size[0] * dpr, i.padding * dpr);
    let x = inset;
    let mid = (strip[1] + strip[3]) / 2.0;
    let icon = [x, mid - side / 2.0, x + side, mid + side / 2.0];
    (icon, [icon[2] + gap, strip[1], icon[2] + gap + s.size[0] * dpr, strip[3]])
}

/// 展开时的聊天面板（物理像素）：导航条下面，离窗口左边、下边 `[ui.chat]` size[1]，宽 size[0]。
pub fn chat_panel(theme: &Theme, win: [f32; 2], dpr: f32) -> Rect {
    let s = theme.ui_style("chat", &[]);
    let m = s.size[1] * dpr;
    [m, nav_strip(theme, win, dpr)[3], m + s.size[0] * dpr, win[1] - m]
}

/// 画聊天面板（CHAT 层）：每个显示它的页面都调这一个，面板的状态是外壳那一份（`Cx::chat`）。返回 egui 输入框的位置。
pub fn chat(ui: &mut Ui, pane: &mut ChatPane, snap: &Arc<Snapshot>, theme: &Theme, win: [f32; 2], dpr: f32) -> Fields {
    ui.layer(CHAT, |ui| pane.frame(ui, snap, theme, win, dpr))
}

/// 聊天收起后左下角叫回它的圆钮（物理像素）。
pub fn chat_fab(theme: &Theme, win: [f32; 2], dpr: f32) -> Rect {
    let s = theme.ui_style("chat_fab", &[]);
    let (m, [w, h]) = (s.padding * dpr, s.size.map(|v| v * dpr));
    [m, win[1] - m - h, m + w, win[1] - m]
}

/// 白板底部的工具条（物理像素）：在白板露出来的那块（area）里水平居中，下边离 area 下边 `[ui.toolbar]` padding；size 是条的宽高（toolbar.rs 按钮数量出）。
pub fn toolbar(theme: &Theme, area: Rect, size: [f32; 2], dpr: f32) -> Rect {
    let bottom = area[3] - theme.ui_style("toolbar", &[]).padding * dpr;
    let x = (area[0] + area[2] - size[0]) / 2.0;
    [x, bottom - size[1], x + size[0], bottom]
}

/// 白板托盘各块的位置（物理像素）。
pub struct TrayRects {
    pub panel: Rect,
    /// 顶上一行的把手（点按区）、右上去收集盒页的小圆钮。
    pub handle: Rect,
    pub inbox: Rect,
    /// 一行卡所在的那条（卡左右滚动、在它里面裁）。
    pub row: Rect,
}

/// 白板托盘（物理像素）：在白板露出来的那块（area）里，左右、底边各留 `[ui.tray]` size；高 = 内边距 + 把手行 + 最高的卡 + 内边距。
/// rise：升起了几成（0 在屏外、1 到位）。托盘所有的位置只在这里定。
pub fn tray(theme: &Theme, area: Rect, rise: f32, dpr: f32) -> TrayRects {
    let (t, handle, card) = (theme.ui_style("tray", &[]), theme.ui_style("tray_handle", &[]), theme.ui_style("inbox_card_tray", &[]));
    let (side, gap, pad) = (t.size[0] * dpr, t.size[1] * dpr, t.padding * dpr);
    let head = handle.size[1] * dpr;
    let h = pad + head + card.size[1] * dpr + pad;
    let bottom = area[3] - gap + (1.0 - rise) * (h + gap);
    let panel = [area[0] + side, bottom - h, area[2] - side, bottom];
    let mid = (panel[0] + panel[2]) / 2.0;
    let btn = theme.ui_style("toolbar_glyph", &[]).size.map(|v| v * dpr);
    let top = panel[1] + pad;
    TrayRects {
        panel,
        handle: [mid - handle.size[0] * dpr / 2.0, panel[1], mid + handle.size[0] * dpr / 2.0, top + head],
        inbox: [panel[2] - pad - btn[0], panel[1] + (pad + head - btn[1]) / 2.0, panel[2] - pad, panel[1] + (pad + head + btn[1]) / 2.0],
        row: [panel[0] + pad, top + head, panel[2] - pad, panel[3] - pad],
    }
}

/// 白板露出来的那块（物理像素）：导航条下面；聊天面板展开时在它右边，收起时整宽。
pub fn board_area(theme: &Theme, folded: bool, win: [f32; 2], dpr: f32) -> Rect {
    let left = if folded { 0.0 } else { chat_panel(theme, win, dpr)[2] };
    [left, nav_strip(theme, win, dpr)[3], win[0], win[1]]
}

/// 导航的 id；点了第 i 项发 `Picked(nav_id(), i)`，i 是页面表（`Nav::rows`）的第几行。
pub fn nav_id() -> kb_ui::Id {
    kb_ui::Id::new("nav")
}

/// 三层摆完交给 egui 和意图分发的东西。
pub struct Panels {
    pub fields: Fields,
    pub crumb_names: Vec<String>,
}

/// 面包屑、右上角工具条、（page）沉浸编辑页、聊天栏，按 z 序从下往上摆进同一个 Ui（导航在 `run` 里压最上）。path：进了哪些框。
/// zen：编辑页开着或别的页盖住白板，面包屑和工具条退下（搜索框没有矩形，egui 那边也就不摆）；聊天照样画在编辑页上面（收起时是左下角叫出它的圆钮）。
#[allow(clippy::too_many_arguments)]
pub fn panels(ui: &mut Ui, theme: &Theme, pane: &mut ChatPane, bar: &mut Bar, tools: &Tools, crumbs_bar: &mut Crumbs, snap: &Arc<Snapshot>, view: &Viewport, path: &[kb_domain::Id], zen: bool, page: impl FnOnce(&mut Ui)) -> Panels {
    let dpr = view.dpr as f32;
    let win = [view.size[0] as f32, view.size[1] as f32];
    let area = board_area(theme, pane.folded, win, dpr);
    let crumb_names = crumbs::names(snap, path);
    if !zen {
        ui.layer(CRUMBS, |ui| crumbs_bar.frame(ui, theme, &crumb_names, area, dpr));
        ui.layer(TOOLBAR, |ui| bar.frame(ui, theme, area, dpr, tools));
        // 左下的张数在聊天收起后让开左下角的圆钮。
        let left = if pane.folded { chat_fab(theme, win, dpr)[2] } else { area[0] };
        ui.layer(CRUMBS, |ui| bar.status.frame(ui, theme, view.zoom, board_status::count(snap, path), area, left, dpr));
    }
    page(ui);
    let fields = chat(ui, pane, snap, theme, win, dpr);
    Panels { fields, crumb_names }
}
