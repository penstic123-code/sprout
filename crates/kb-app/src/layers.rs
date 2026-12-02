//! 叠在页面上的 kb-ui 层：一帧只有一个 kb-ui `Ui`，`run` 是画这一帧的唯一入口（动效开关、建 Ui、画页面、画导航、收尾）；
//! 各层的 z 序（下面的 `Layer` 常量，数大的在上；谁拿到指针由 kb-ui 的命中表定，只有 `Layer::BASE` 的地方归白板）；
//! 外壳的摆放：每层一个函数（`nav_strip` 顶部导航那一条、`chat_panel` 聊天面板、`chat_fab` 收起后的圆钮、`toolbar` 白板底部的工具条），输入窗口大小和主题段，输出矩形；
//! 白板露出来的那块（`board_area`：聊天面板右边、导航条下面）由它们推出来。聊天栏、右上角工具条、左上位置栏三层按 z 序摆（窗口和整窗截图共用）。

use std::sync::Arc;

use kb_domain::Snapshot;
use kb_scene::{Viewport, draw::Rect};
use kb_theme::Theme;
use kb_ui::{Icon, Input, Layer, NavItem, Output, Ui, UiState};

use crate::{board_bar::{Bar, Tools}, chat::{ChatPane, Fields}, crumbs::Crumbs, page::Nav, search::Search, search_overlay};

/// 白板上的按钮：建议线的确认 / 拒绝、提议框的确认 / 拒绝、选中物上方的浮条。
pub const LINES: Layer = Layer(1);
/// 白板底部的工具条（toolbar.rs，连同它弹出的画笔小纸、"⋯"菜单）。
pub const INK: Layer = Layer(2);
pub const CRUMBS: Layer = Layer(3);
/// 右上角的工具条（搜索、聚焦、树状图）；白板的右键菜单也在这一格（盖在浮条、底部工具条上面，和右上角工具条不重叠）。
pub const TOOLBAR: Layer = Layer(4);
/// 只盖白板露出来的那块的一格（白板上的各层都在它下面，不和聊天面板、导航重叠）：盖层页（overlays.rs 的表，同时只开一个）、
/// 白板托盘、聚焦看（这两样只在白板上开，盖层页开着时收起）都在这里。
pub const COVER: Layer = Layer(5);
/// 沉浸编辑页（page_view.rs）：桌面盖住整窗，白板、闪卡页和它们的控件都在下面；开着时不画导航，聊天叫出来时在它上面一层。
pub const PAGE: Layer = Layer(6);
pub const CHAT: Layer = Layer(7);
/// 顶部导航。
pub const NAV: Layer = Layer(8);
/// 播放（play_view.rs）：整窗压一层深墨，导航、聊天栏都在下面，只看卡；从播放里打开的聚焦看也画在这一格（在播放之后画，压在上面）。
pub const PLAY: Layer = Layer(9);
/// 搜索浮层：蒙层盖住包括导航在内的整窗。
pub const SEARCH: Layer = Layer(10);
/// 拖文件进窗的蒙层（drop_overlay.rs）：整窗，比搜索还高（拖着文件时搜索不会开着）。
pub const DROP: Layer = Layer(11);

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
    /// 沉浸（编辑页、复习、阅读、播放）：导航退下。
    pub zen: bool,
    /// 沉浸里指针靠上就把导航浮出来（复习、阅读）；false = 一直不出。只在 zen 时有意义。
    pub peek: bool,
}

/// 画这一帧的 kb-ui：draw 里按层从下往上摆（`Ui::layer`），最后外壳的导航压在最上面（沉浸时不画），收尾拿到合成好的绘制清单和全部事件。
pub fn run<R>(p: &Pass, st: &mut UiState, nav: &mut Nav, draw: impl FnOnce(&mut Ui) -> R) -> (R, Output) {
    st.set_reduced(p.reduced);
    let mut ui = Ui::new(p.theme, st, p.input, p.dpr, p.now);
    let r = draw(&mut ui);
    nav.items.clear();
    let memo = nav.memo_here();
    nav.items.extend(nav.rows.iter().enumerate().map(|(i, r)| NavItem { name: if memo && r.opens == crate::page::Opens::New { crate::page::MEMO } else { r.name }, icon: r.icon, current: i == nav.current, corner: r.corner, raised: r.corner && matches!(r.opens, crate::page::Opens::Page(_)) }));
    // 沉浸里指针落进导航那一条（整条的高，同窗口宽）才浮出来；浮出后条盖着指针，所以不会闪。
    let near = p.peek && p.input.pointer.is_some_and(|pt| kb_scene::draw::contains(nav_strip(p.theme, p.win, p.dpr), pt));
    if !p.zen || near {
        ui.layer(NAV, |ui| {
            ui.navbar(nav_id(), nav_strip(p.theme, p.win, p.dpr), &nav.items, nav_icons_only(p.theme, p.win, p.dpr), &mut nav.measure);
            // 沉浸页浮出导航时左上角是页自己的返回钮，品牌字不画（免得压在返回钮上）。
            if !p.zen {
                let (icon, text) = logo(p.theme, p.win, p.dpr);
                ui.icon_as(icon, Icon::Sprout, "logo_icon");
                ui.label(text, crate::brand::WORDMARK, "logo");
            }
        });
    }
    // 全局状态条：每页同一处、同一条路（notice.rs），沉浸时也留着（失败的话不该被页面吞掉）。
    ui.layer(NAV, |ui| nav.notice.frame(ui, p.theme, nav_strip(p.theme, p.win, p.dpr), p.win, p.dpr, &mut nav.measure));
    if let Some(s) = p.search {
        ui.layer(SEARCH, |ui| search_overlay::frame(ui, p, s));
    }
    (r, ui.finish())
}

/// 顶部导航那一条（物理像素）：窗口顶上整宽，高取 `[ui.nav_strip]`；胶囊、圆钮在条里怎么排归 kb-ui navbar。
pub fn nav_strip(theme: &Theme, win: [f32; 2], dpr: f32) -> Rect {
    [0.0, 0.0, win[0], theme.ui_style("nav_strip", &[]).size[1] * dpr]
}

/// 窄窗口规矩（`[ui.narrow]`：size[0] 以下导航只留图标，size[1] 以下聊天面板自动收起；窗口宽按逻辑像素比）。导航那一条要不要只留图标。
pub fn nav_icons_only(theme: &Theme, win: [f32; 2], dpr: f32) -> bool {
    win[0] / dpr < theme.ui_style("narrow", &[]).size[0]
}

/// 窗口窄到聊天面板该自动收起（`ChatPane::fit` 在窗口刚变窄的那一帧收一次，用户之后想展开照常展开）。
pub fn chat_auto_fold(theme: &Theme, win: [f32; 2], dpr: f32) -> bool {
    win[0] / dpr < theme.ui_style("narrow", &[]).size[1]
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

/// 展开时的聊天面板（物理像素）：导航条下面，离窗口左边、下边 `[ui.chat]` size[1]，宽 width（逻辑像素；默认 `chat_open`，用户拖过的存在设置里）。
pub fn chat_panel(theme: &Theme, width: f32, win: [f32; 2], dpr: f32) -> Rect {
    let m = theme.ui_style("chat", &[]).size[1] * dpr;
    [m, nav_strip(theme, win, dpr)[3], m + width * dpr, win[1] - m]
}

/// 聊天面板此刻最宽能拖到多少（逻辑像素）：`[ui.chat_width]` max，窗口窄时让给白板（至少留 board_min），但不窄过 min。
pub fn chat_max(theme: &Theme, win_w: f32) -> f32 {
    let r = &theme.ui.chat_width;
    r.max.min(win_w - theme.ui_style("chat", &[]).size[1] - r.board_min).max(r.min)
}

/// 聊天面板展开、还没拖过时的宽（逻辑像素）：`[ui.chat]` size[0]；`board_area` 的 side 参数。
pub fn chat_open(theme: &Theme) -> Option<f32> {
    Some(theme.ui_style("chat", &[]).size[0])
}

/// 面板内边缘那条能抓着拖宽的缝（物理像素）：跨在右边缘两侧各 `[ui.chat_width]` grip，高同面板。
pub fn chat_grip(theme: &Theme, panel: Rect, dpr: f32) -> Rect {
    let g = theme.ui.chat_width.grip * dpr;
    [panel[2] - g, panel[1], panel[2] + g, panel[3]]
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

/// 白板底部的工具条（物理像素）：在白板露出来的那块（area）里水平居中，下边离托盘上边 `[ui.toolbar]` padding；size 是条的宽高（toolbar.rs 按钮数量出）。
/// rise：托盘升起了几成。收着时托盘上边就是 area 下边，升起时条跟着坐在托盘上面（托盘开着时收集盒钮也得点得到）。
pub fn toolbar(theme: &Theme, area: Rect, size: [f32; 2], dpr: f32, rise: f32) -> Rect {
    let bottom = tray(theme, area, rise, dpr).panel[1] - theme.ui_style("toolbar", &[]).padding * dpr;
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
/// side：聊天面板展开时的宽（逻辑像素，`ChatPane::side`），None = 收起。
pub fn board_area(theme: &Theme, side: Option<f32>, win: [f32; 2], dpr: f32) -> Rect {
    let left = side.map_or(0.0, |w| chat_panel(theme, w, win, dpr)[2]);
    [left, nav_strip(theme, win, dpr)[3], win[0], win[1]]
}

/// 盖层页的底（COVER 层，整窗）：页只摆在白板露出来的那块里，导航那一行、聊天栏后面也得盖住，白板才不从页的四周透出来。
/// 指针也一并挡下：点不到底下的白板（聊天、导航在更上的层，照常接）。页自己不铺底、不挡；外壳和离屏截图都调这一个。
pub fn cover_back(ui: &mut Ui, theme: &Theme, win: [f32; 2]) {
    let color = theme.ui_style("cover_back", &[]).fill.0;
    let rect = [0.0, 0.0, win[0], win[1]];
    ui.layer(COVER, |ui| {
        ui.claim(rect);
        ui.prims([kb_scene::draw::Prim::Fill { rect, radius: 0.0, corner: 1.0, color }]);
    });
}

/// 导航的 id；点了第 i 项发 `Picked(nav_id(), i)`，i 是页面表（`Nav::rows`）的第几行。
pub fn nav_id() -> kb_ui::Id {
    kb_ui::Id::new("nav")
}

/// 位置栏、右上角工具条、缩放百分比：画在盖层页、聚焦看（COVER）之前——绘制顺序就是上下顺序（见 `Ui::layer`），
/// 晚摆会盖在聚焦看的卡上、和它自己的按钮叠在一起。zen：编辑页开着或别的页盖住白板时退下（搜索框没有矩形，egui 那边也就不摆）。
#[allow(clippy::too_many_arguments)]
pub fn bars(ui: &mut Ui, theme: &Theme, pane: &ChatPane, bar: &mut Bar, tools: &Tools, crumbs_bar: &mut Crumbs, snap: &Arc<Snapshot>, view: &Viewport, here: Option<kb_domain::Id>, path: &[kb_domain::Id], has_back: bool, zen: bool) {
    if zen {
        return;
    }
    let dpr = view.dpr as f32;
    let win = [view.size[0] as f32, view.size[1] as f32];
    let area = board_area(theme, pane.side(theme, win[0] / dpr), win, dpr);
    ui.layer(CRUMBS, |ui| crumbs_bar.frame(ui, theme, snap, here, path, has_back, area, dpr));
    ui.layer(TOOLBAR, |ui| bar.frame(ui, theme, area, dpr, tools));
    ui.layer(TOOLBAR, |ui| crate::board_list::switch(ui, theme, area, dpr, false, &mut bar.measure));
    // 左下的张数在聊天收起后让开左下角的圆钮。
    let left = if pane.folded { chat_fab(theme, win, dpr)[2] } else { area[0] };
    // 缩放百分比让开右上的"白板 | 目录"。
    let beside = [area[0], area[1], crate::board_list::switch_rect(theme, area, dpr)[0], area[3]];
    ui.layer(CRUMBS, |ui| bar.status.frame(ui, theme, snap, path, view.zoom, beside, left, dpr));
}

/// （page）沉浸编辑页、聊天栏，按 z 序摆进同一个 Ui（导航在 `run` 里压最上）；聊天照样画在编辑页上面（收起时是左下角叫出它的圆钮）。
pub fn panels(ui: &mut Ui, theme: &Theme, pane: &mut ChatPane, snap: &Arc<Snapshot>, view: &Viewport, page: impl FnOnce(&mut Ui)) -> Fields {
    let dpr = view.dpr as f32;
    let win = [view.size[0] as f32, view.size[1] as f32];
    page(ui);
    chat(ui, pane, snap, theme, win, dpr)
}
