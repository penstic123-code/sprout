//! 位置栏（kb-ui 画，白板露出来那块的左上角：导航条下面、聊天面板右边）：第一格显示当前地图名（"主地图 ▾" 或独立地图名 + " ▾"），
//! 点击用 `PopMenu` 弹出地图下拉（主地图 + 各独立地图按 `map_state.ord` + "＋ 新地图"）；后面是眼前在哪几层区域里，层级之间一枚 › 箭头。
//! 在哪里每帧从画出来的东西算（`located`，只读这一帧摊开的区域，不另查）；当 `here` 为独立地图框时跳过该地图框自身。
//! 纯文字，没有框、没有底：外面几格是 `[ui.crumb]`（淡），最里面一格是 `[ui.crumb_current]`（大一档、墨色），每一格都能点；
//! 箭头是 `[ui.crumb_arrow]`；离窗口边、行高跟 `[ui.board_bar]`；下拉菜单直接复用 `PopMenu`（`[ui.board_menu]` / `[ui.board_item]`）。

use std::collections::HashMap;

use kb_domain::{Id, Snapshot};
use kb_layout::space::ancestors;
use kb_scene::{draw::Rect, hit::Index};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Measure as _, Ui, font_of, id::Id as UiId};

use crate::{
    measure::Measure,
    pop_menu::{PopMenu, Row, column},
};

/// 地图下拉菜单里点中的项。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapPick {
    Main,
    Map(Id),
    NewMap,
}

/// 位置栏除第一格之外每一格对应的跳转目标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellTarget {
    Region(Id),
    Frame(Id),
}

pub struct Crumbs {
    measure: Measure,
    menu: PopMenu<MapPick, ()>,
    /// 本帧第一格（地图名 ▾）的屏幕矩形，用于锚定下拉菜单。
    first_rect: Rect,
    /// 本帧第一格之后各格对应的跳转目标（下标 0 对应 `id(0)`）。
    targets: Vec<CellTarget>,
}

impl Default for Crumbs {
    fn default() -> Self {
        Self {
            measure: Measure::default(),
            menu: PopMenu::new("crumbs_map_menu"),
            first_rect: [0.0; 4],
            targets: Vec::new(),
        }
    }
}

/// 眼前在哪几层框里（从外往里的实例 id）：从里往外找第一块"包含 area 中心、而且屏上短边不小于 area 短边 share 倍"的区域，连它外面各层。
/// 当 `here` 为独立地图 / 单独打开的框时，跳过 `here` 自身及其外层，只列当前地图内部嵌套的区域。
pub fn located(index: &Index, snap: &Snapshot, area: Rect, here: Option<Id>, share: f32) -> Vec<Id> {
    let short = |r: Rect| (r[2] - r[0]).min(r[3] - r[1]);
    let least = short(area) * share;
    let deepest = index.region_at([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]);
    let big = deepest.and_then(|hit| ancestors(snap, hit).find(|i| index.rect(i.id).is_some_and(|r| short(r) >= least)));
    match big {
        Some(inner) => {
            let mut path: Vec<Id> = ancestors(snap, inner.id).map(|i| i.id).collect();
            path.reverse();
            if let Some(h) = here
                && let Some(pos) = path.iter().position(|&id| id == h)
            {
                path.drain(..=pos);
            }
            path
        }
        None => Vec::new(),
    }
}

/// 主地图显示名。
pub const MAIN_MAP: &str = "主地图";
/// 返回栈非空时位置栏最右端的轻量返回钮（复用 `[ui.crumb]`）。
const BACK: &str = "← 返回";

/// 位置栏点击意图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 地图下拉菜单里选中了某张地图或"＋ 新地图"。
    SwitchMap(MapPick),
    /// 点了主地图的某个顶层 Region 格。
    Region(Id),
    /// 点了某个区域框格。
    Frame(Id),
    /// 点了最右端的「← 返回」。
    Back,
}

fn map_id() -> UiId {
    UiId::new("crumbs").part("map")
}

fn cell_id(k: usize) -> UiId {
    UiId::new("crumbs").child(k)
}

fn back_id() -> UiId {
    UiId::new("crumbs").part("back")
}

/// 当前地图的显示名（不含下拉箭头）。
pub fn map_title(snap: &Snapshot, here: Option<Id>) -> String {
    let Some(h) = here else { return MAIN_MAP.to_string() };
    snap.instance(h)
        .and_then(|i| snap.nodes.get(&i.node))
        .map(|n| n.title.trim())
        .filter(|t| !t.is_empty())
        .unwrap_or("未命名")
        .to_string()
}

/// 按 `map_state.ord` 排好的全部独立地图（架子根上 `kind == map` 且未删除的框实例）。
pub fn maps_ordered(snap: &Snapshot, map_ord: &HashMap<String, i64>) -> Vec<(Id, String)> {
    let mut list: Vec<(i64, Id, String)> = snap
        .instances
        .iter()
        .filter(|i| kb_domain::shelf::holds(i) && i.parent.is_none())
        .filter_map(|i| {
            let n = snap.nodes.get(&i.node)?;
            if n.kind != kb_domain::board::MAP || n.status.retired() {
                return None;
            }
            let title = if n.title.trim().is_empty() { "未命名".to_string() } else { n.title.clone() };
            let ord = map_ord.get(&i.id.to_string()).copied().unwrap_or(i64::MAX);
            Some((ord, i.id, title))
        })
        .collect();
    list.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    list.into_iter().map(|(_, id, title)| (id, title)).collect()
}

impl Crumbs {
    pub fn close_menu(&mut self) -> bool {
        self.menu.close()
    }

    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// 菜单开着时吃掉落在菜单外的点击并收起。
    pub fn eat(&mut self, q: [f32; 2]) -> bool {
        self.menu.eat(q)
    }

    /// here：当前所在地图（None = 主地图，Some(id) = 独立地图框）；path：当前地图内眼前在哪几层框里；
    /// has_back：返回栈非空时在最右端画「← 返回」；area：白板露出来的那块（物理像素）。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, snap: &Snapshot, here: Option<Id>, path: &[Id], has_back: bool, area: Rect, d: f32) {
        let bar = theme.ui_style("board_bar", &[]);
        let arrow = ui.size("crumb_arrow");
        let mut x = area[0] + bar.padding * d;

        // 构造所有格子：第 0 格永远是当前地图名 + " ▾"，后面是当前地图内的区域层。
        let first_label = format!("{} ▾", map_title(snap, here));
        let mut tail: Vec<(String, CellTarget)> = Vec::new();
        if here.is_none()
            && let Some(first_id) = path.first()
            && let Some(inst) = snap.instance(*first_id)
            && let Some(reg) = snap.regions.get(&inst.region)
            && reg.id != kb_domain::shelf::ID
            && !reg.name.is_empty()
            && reg.name != "main"
            && reg.name != MAIN_MAP
        {
            tail.push((reg.name.clone(), CellTarget::Region(reg.id)));
        }
        for &fid in path {
            if Some(fid) == here {
                continue;
            }
            let title = snap
                .instance(fid)
                .and_then(|i| snap.nodes.get(&i.node))
                .map(|n| n.title.clone())
                .unwrap_or_default();
            match tail.last_mut() {
                Some(prev) if prev.0 == title => *prev = (title, CellTarget::Frame(fid)),
                _ => tail.push((title, CellTarget::Frame(fid))),
            }
        }
        self.targets = tail.iter().map(|(_, t)| *t).collect();

        let total = 1 + tail.len();
        let last = total - 1;
        // 画第 0 格（当前地图名 ▾）。
        {
            let part = if last == 0 { "crumb_current" } else { "crumb" };
            let s = theme.ui_style(part, &[]);
            let h = s.size[1] * d;
            let top = area[1] + bar.padding * d + (bar.size[1] * d - h) / 2.0;
            let w = (self.measure.width(&first_label, font_of(&s.title, &theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d).ceil() + s.padding * d * 2.0;
            let cell = [x, top, x + w, top + h];
            self.first_rect = cell;
            ui.button_faded(map_id(), cell, None, &first_label, part, Flags { selected: self.menu.is_open(), disabled: false }, 1.0);
            ui.claim(cell);
            x = cell[2];
        }
        // 画后续各格。
        for (k, (raw, _)) in tail.iter().enumerate() {
            let (name, fade) = theme.shown_title(raw);
            let part = if k + 1 == last { "crumb_current" } else { "crumb" };
            let s = theme.ui_style(part, &[]);
            let h = s.size[1] * d;
            let top = area[1] + bar.padding * d + (bar.size[1] * d - h) / 2.0;
            let pad = theme.ui_style("crumb", &[]).padding * d;
            ui.icon_as([x + pad, top, x + pad + arrow[0], top + h], Icon::ChevronRight, "crumb_arrow");
            x += pad * 2.0 + arrow[0];
            let w = (self.measure.width(name, font_of(&s.title, &theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d).ceil() + s.padding * d * 2.0;
            let cell = [x, top, x + w, top + h];
            ui.button_faded(cell_id(k), cell, None, name, part, Flags::default(), fade);
            ui.claim(cell);
            x = cell[2];
        }
        if has_back {
            let s = theme.ui_style("crumb", &[]);
            let h = s.size[1] * d;
            let top = area[1] + bar.padding * d + (bar.size[1] * d - h) / 2.0;
            let gap = s.padding * d;
            x += gap;
            let w = (self.measure.width(BACK, font_of(&s.title, &theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d).ceil() + s.padding * d * 2.0;
            let cell = [x, top, x + w, top + h];
            ui.button_faded(back_id(), cell, None, BACK, "crumb", Flags::default(), 1.0);
            ui.claim(cell);
        }
        // 地图下拉菜单直接复用 PopMenu（画在 POPUP 层，挡住底层点击）。
        self.menu.frame(ui, theme, d, area);
    }

    /// 处理位置栏与地图下拉菜单事件。
    pub fn handle(&mut self, events: &[Event], snap: &Snapshot, here: Option<Id>, map_ord: &HashMap<String, i64>) -> Option<Action> {
        if let Some((pick, ())) = self.menu.handle(events) {
            return Some(Action::SwitchMap(pick));
        }
        for e in events {
            let Event::Clicked(i) = *e else { continue };
            if i == map_id() {
                if self.menu.is_open() {
                    self.menu.close();
                } else {
                    let mut rows = vec![Row {
                        act: MapPick::Main,
                        icon: Some(Icon::Board),
                        label: MAIN_MAP.to_string(),
                        selected: here.is_none(),
                    }];
                    for (id, title) in maps_ordered(snap, map_ord) {
                        rows.push(Row {
                            act: MapPick::Map(id),
                            icon: Some(Icon::Board),
                            label: title,
                            selected: here == Some(id),
                        });
                    }
                    let foot = Row {
                        act: MapPick::NewMap,
                        icon: None,
                        label: "＋ 新地图".to_string(),
                        selected: false,
                    };
                    let anchor = [self.first_rect[0], self.first_rect[3], self.first_rect[0], self.first_rect[3]];
                    self.menu.open(anchor, column(rows), Some(foot), ());
                }
                return None;
            }
            if i == back_id() {
                return Some(Action::Back);
            }
            if let Some(k) = (0..self.targets.len()).find(|&k| i == cell_id(k)) {
                return Some(match self.targets[k] {
                    CellTarget::Region(r) => Action::Region(r),
                    CellTarget::Frame(f) => Action::Frame(f),
                });
            }
        }
        None
    }
}

/// 面包屑每层的名字（编辑页顶部路径小字用）：根空间（非架子区域名）、再是路上每个框的标题；在根空间（路径为空）时为空。
pub fn names(snap: &Snapshot, path: &[Id]) -> Vec<String> {
    let Some(first) = path.first() else { return Vec::new() };
    let inst = |id: &Id| snap.instances.binary_search_by_key(id, |i| i.id).ok().map(|k| &snap.instances[k]);
    let root = inst(first)
        .filter(|i| !kb_domain::shelf::holds(i))
        .and_then(|i| snap.regions.get(&i.region))
        .map(|r| r.name.clone());
    let titles = path.iter().map(|id| inst(id).and_then(|i| snap.nodes.get(&i.node)).map(|n| n.title.clone()).unwrap_or_default());
    root.into_iter().chain(titles).collect()
}
