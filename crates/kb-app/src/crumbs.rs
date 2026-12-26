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
    egui_layer::{field, Ending, LineEdit},
    measure::Measure,
    pop_menu::{Col, PopMenu, Row},
};

/// 位置栏除第一格之外每一格对应的跳转目标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellTarget {
    Region(Id),
    Frame(Id),
}

pub struct Crumbs {
    measure: Measure,
    menu: PopMenu<Action, ()>,
    /// 本帧第一格（地图名 ▾）的屏幕矩形和字样部件：锚定下拉菜单，改名输入框照它摆。
    first_rect: Rect,
    first_part: &'static str,
    /// 本帧第一格之后各格对应的跳转目标（下标 0 对应 `id(0)`）。
    targets: Vec<CellTarget>,
    /// 上一次点第一格的时刻（两下在 `interact::DOUBLE_CLICK` 内 = 双击）。
    tapped: Option<std::time::Instant>,
    /// 上一次点下拉菜单里哪张地图的那一行、什么时候（同一行两下够近 = 双击 = 就在那一行上改名）。
    tapped_row: Option<(Option<Id>, std::time::Instant)>,
    /// 正在就地改名的地图（None = 主地图）、缓冲区、输入框摆在哪（None = 第一格，Some = 下拉菜单第几列第几行）；写完存进 `renamed`，由外壳发命令。
    renaming: Option<(Option<Id>, LineEdit, Option<(usize, usize)>)>,
    /// 刚刚在框外按下（左侧图标 / 内边距）失焦提交的那一处，松手那一帧不再记入 `tapped_row` / `tapped`。
    just_blurred: Option<Option<(usize, usize)>>,
    renamed: Option<(Option<Id>, String)>,
}

impl Default for Crumbs {
    fn default() -> Self {
        Self {
            measure: Measure::default(),
            menu: PopMenu::new("crumbs_map_menu"),
            first_rect: [0.0; 4],
            first_part: "crumb_current",
            targets: Vec::new(),
            tapped: None,
            tapped_row: None,
            renaming: None,
            just_blurred: None,
            renamed: None,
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

/// 位置栏点击意图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 地图下拉菜单：换到主地图 / 某张独立地图 / 新建一张 / 当前地图换底纹（`[float_bar] map_backdrops` 的第几种）。
    Main,
    Map(Id),
    NewMap,
    Backdrop(usize),
    /// 双击第一格：就地改当前地图的名字（主地图和独立地图同一处）。
    Rename,
    /// 点了主地图的某个顶层 Region 格。
    Region(Id),
    /// 点了某个区域框格。
    Frame(Id),
    /// 点了最右端的返回图标（镜头返回栈）。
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

/// 地图的名片实例：独立地图是它的框，主地图是名片（还没建过 = None）。
fn hub(snap: &Snapshot, here: Option<Id>) -> Option<&kb_domain::Instance> {
    match here {
        Some(h) => snap.instance(h),
        None => kb_domain::board::main_hub(snap),
    }
}

/// 当前地图的显示名（不含下拉箭头）。
pub fn map_title(theme: &Theme, snap: &Snapshot, here: Option<Id>) -> String {
    let Some(node) = hub(snap, here).and_then(|i| snap.nodes.get(&i.node)) else { return kb_domain::board::MAIN_NAME.to_string() };
    theme.shown_title(&node.title).0.to_string()
}

/// 当前地图选的底纹（框皮肤名）；没选就是名单第一种（桌面）。
fn backdrop_of(theme: &Theme, snap: &Snapshot, here: Option<Id>) -> String {
    let own = hub(snap, here).and_then(|i| i.style.as_deref()).and_then(|t| theme.parse_patch(t).ok()).and_then(|p| p.frame);
    own.unwrap_or_else(|| theme.float_bar.map_backdrops[0].clone())
}

/// 按 `map_state.ord` 排好的全部独立地图（`kb_domain::board::maps`）。
pub fn maps_ordered(theme: &Theme, snap: &Snapshot, map_ord: &HashMap<String, i64>) -> Vec<(Id, String)> {
    let mut list: Vec<(i64, Id, String)> = kb_domain::board::maps(snap)
        .map(|i| (map_ord.get(&i.id.to_string()).copied().unwrap_or(i64::MAX), i.id, theme.shown_title(&snap.nodes[&i.node].title).0.to_string()))
        .collect();
    list.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    list.into_iter().map(|(_, id, title)| (id, title)).collect()
}

impl Crumbs {
    pub fn close_menu(&mut self) -> bool {
        let closed = self.menu.close();
        if closed {
            self.just_blurred = None;
        }
        closed
    }

    /// 开始就地改名：map = None 是主地图；原文整段选中。
    pub fn rename(&mut self, map: Option<Id>, was: String) {
        self.tapped = None;
        self.just_blurred = None;
        self.renaming = Some((map, LineEdit::new(was).selecting(), None));
    }

    /// 切页、关窗、退到托盘前把正在改的地图名收进 `renamed`（非空且改动过才存），由外壳取走发 `map_set`。
    pub fn flush(&mut self) {
        let Some((map, e, _)) = self.renaming.take() else { return };
        let now = e.text.trim().to_string();
        if !now.is_empty() && now != e.was {
            self.renamed = Some((map, now));
        }
    }

    /// 写完的新名（没改、清空都不存）；外壳取走后发 `map_set`。
    pub fn take_renamed(&mut self) -> Option<(Option<Id>, String)> {
        self.renamed.take()
    }

    /// egui 输入框放在名字原来的位置（同一档字样、垂直居中）：第一格，或下拉菜单里那一行（图标后面）。改名期间那里不画字（`frame` / `fill_menu`），只剩输入框。
    /// 菜单里改着名、菜单收了（点外面、Esc）：打过的字照样存。写完收进 `renamed`。
    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        let Some((_, e, row)) = &mut self.renaming else {
            if ctx.input(|i| !i.pointer.primary_down() && !i.pointer.any_released()) {
                self.just_blurred = None;
            }
            return;
        };
        let row_pos = *row;
        let spot = match row_pos {
            None => Some((self.first_part, self.first_rect, 0.0)),
            Some((c, k)) => self.menu.row_rect(c, k).map(|r| {
                let pad = theme.ui_style("board_item", &[]).padding;
                ("board_item", r, theme.ui_style("icon", &[]).size[0] + pad / 2.0)
            }),
        };
        let done = match spot {
            None => true,
            Some((part, rect, lead)) => {
                let s = theme.ui_style(part, &[]);
                let r = rect.map(|v| v / dpr);
                let (line, x) = (s.title.line(1.0), r[0] + s.padding + lead);
                let y = (r[1] + r[3] - line) / 2.0;
                let min_w = if row_pos.is_none() { theme.ui_style("board_menu", &[]).size[0] - s.padding * 2.0 } else { s.title.size };
                let resp = field(ctx, "crumb-map-name", [x, y], s.title.color.0, s.title.size, s.title.weight, |ui| {
                    e.edit(ui, [(r[2] - s.padding - x).max(min_w), line], "crumb-map-edit", |t| t)
                });
                e.end(ctx, &resp) == Ending::Commit
            }
        };
        if done {
            if ctx.input(|i| i.pointer.primary_down() || i.pointer.any_released()) {
                self.just_blurred = Some(row_pos);
            }
            self.flush();
        }
    }

    pub fn menu_open(&self) -> bool {
        self.menu.is_open()
    }

    /// here：当前所在地图（None = 主地图，Some(id) = 独立地图框）；path：当前地图内眼前在哪几层框里；
    /// has_back：返回栈非空时在最右端画返回图标；area：白板露出来的那块（物理像素）。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, snap: &Snapshot, here: Option<Id>, path: &[Id], has_back: bool, area: Rect, d: f32) {
        let bar = theme.ui_style("board_bar", &[]);
        let arrow = ui.size("crumb_arrow");
        let mut x = area[0] + bar.padding * d;

        // 构造所有格子：第 0 格永远是当前地图名 + " ▾"，后面是当前地图内的区域层。
        let first_label = format!("{} ▾", map_title(theme, snap, here));
        let mut tail: Vec<(String, CellTarget)> = Vec::new();
        if here.is_none()
            && let Some(first_id) = path.first()
            && let Some(inst) = snap.instance(*first_id)
            && let Some(reg) = snap.regions.get(&inst.region)
            && reg.id != kb_domain::shelf::ID
            && !reg.name.is_empty()
            && reg.name != "main"
            && reg.name != kb_domain::board::MAIN_NAME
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
        // 画第 0 格（当前地图名 ▾）。改名期间按输入框当前文字和菜单宽预留宽度，避免和右侧面包屑重叠。
        {
            let part = if last == 0 { "crumb_current" } else { "crumb" };
            let s = theme.ui_style(part, &[]);
            let h = s.size[1] * d;
            let top = area[1] + bar.padding * d + (bar.size[1] * d - h) / 2.0;
            let renaming_first = match &self.renaming {
                Some((_, e, None)) => Some(e.text.as_str()),
                _ => None,
            };
            let text_w = self.measure.width(renaming_first.unwrap_or(first_label.as_str()), font_of(&s.title, &theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d;
            let mut w = text_w.ceil() + s.padding * d * 2.0;
            if renaming_first.is_some() {
                w = w.max(theme.ui_style("board_menu", &[]).size[0] * d);
            }
            let cell = [x, top, x + w, top + h];
            (self.first_rect, self.first_part) = (cell, part);
            let label = if renaming_first.is_some() { "" } else { first_label.as_str() };
            ui.button_faded(map_id(), cell, None, label, part, Flags { selected: self.menu.is_open(), disabled: false }, 1.0);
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
            x = cell[2];
        }
        if has_back {
            let s = theme.ui_style("crumb", &[]);
            let h = s.size[1] * d;
            let top = area[1] + bar.padding * d + (bar.size[1] * d - h) / 2.0;
            let gap = s.padding * d;
            x += gap;
            let cell = [x, top, x + h, top + h];
            crate::page_head::back(ui, theme, back_id(), cell, &mut self.measure);
        }
        // 地图下拉菜单直接复用 PopMenu（画在 POPUP 层，挡住底层点击）。
        self.menu.frame(ui, theme, d, area);
    }

    /// 处理位置栏与地图下拉菜单事件。菜单开着就每帧照快照重排一遍行（换了地图高亮跟过去、改了名字跟着变）。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, snap: &Snapshot, here: Option<Id>, map_ord: &HashMap<String, i64>) -> Option<Action> {
        let act = self.react(events, theme, snap, here, map_ord);
        if self.menu.is_open() {
            self.fill_menu(theme, snap, here, map_ord);
        }
        act
    }

    /// 地图下拉菜单的行：左列主地图 + 各独立地图，右列底纹，底下"＋ 新地图"。点了行不收（换地图看得见、双击能改名），点外面才收。
    fn fill_menu(&mut self, theme: &Theme, snap: &Snapshot, here: Option<Id>, map_ord: &HashMap<String, i64>) {
        let editing = match &self.renaming {
            Some((map, _, Some(_))) => Some(*map),
            _ => None,
        };
        let row = |map: Option<Id>, act: Action, label: String| Row {
            act,
            icon: Some(Icon::Board),
            label: if editing == Some(map) { String::new() } else { label },
            selected: here == map,
        };
        let mut rows = vec![row(None, Action::Main, map_title(theme, snap, None))];
        rows.extend(maps_ordered(theme, snap, map_ord).into_iter().map(|(id, title)| row(Some(id), Action::Map(id), title)));
        let foot = Row { act: Action::NewMap, icon: None, label: "＋ 新地图".to_string(), selected: false };
        let now = backdrop_of(theme, snap, here);
        let edit = theme.float_bar.map_backdrops.iter().enumerate().map(|(k, look)| Row {
            act: Action::Backdrop(k),
            icon: None,
            label: theme.float_bar.style_name(look).to_string(),
            selected: *look == now,
        });
        let cols = vec![Col { head: "", rows }, Col { head: "", rows: edit.collect() }];
        let anchor = [self.first_rect[0], self.first_rect[3], self.first_rect[0], self.first_rect[3]];
        self.menu.open(anchor, cols, Some(foot), ());
        self.menu.opener(self.first_rect);
        self.menu.keep_open();
    }

    fn react(&mut self, events: &[Event], theme: &Theme, snap: &Snapshot, here: Option<Id>, map_ord: &HashMap<String, i64>) -> Option<Action> {
        if let Some((pick, (), at)) = self.menu.pick(events) {
            let map = match pick {
                Action::Main => Some(None),
                Action::Map(id) => Some(Some(id)),
                _ => None,
            };
            if let (Some(map), Some(at)) = (map, at) {
                if self.just_blurred.take() == Some(Some(at)) {
                    return None;
                }
                // 按在正改着名的那一行上：是在输入框里点，不是选地图。
                if matches!(&self.renaming, Some((m, _, Some(_))) if *m == map) {
                    return None;
                }
                if self.tapped_row.take().is_some_and(|(m, t)| m == map && t.elapsed() <= crate::interact::DOUBLE_CLICK) {
                    self.just_blurred = None;
                    self.renaming = Some((map, LineEdit::new(map_title(theme, snap, map)).selecting(), Some(at)));
                    return None;
                }
                self.tapped_row = Some((map, std::time::Instant::now()));
            }
            return Some(pick);
        }
        // 菜单开着时按在地图名上，菜单盖着它、由菜单转告：这一下也算点了一下地图名（收起菜单）。和上一下够近 = 双击 = 改名；不然记作第一下。
        if self.menu.take_opener_press() {
            if matches!(self.renaming, Some((_, _, None))) || self.just_blurred == Some(None) {
                self.just_blurred = None;
                return None;
            }
            if self.tapped.take().is_some_and(|t| t.elapsed() <= crate::interact::DOUBLE_CLICK) {
                return Some(Action::Rename);
            }
            self.tapped = Some(std::time::Instant::now());
        }
        for e in events {
            let Event::Clicked(i) = *e else { continue };
            if i == map_id() {
                if matches!(self.renaming, Some((_, _, None))) || self.just_blurred == Some(None) {
                    self.just_blurred = None;
                    return None;
                }
                if self.tapped.take().is_some_and(|t| t.elapsed() <= crate::interact::DOUBLE_CLICK) {
                    self.menu.close();
                    return Some(Action::Rename);
                }
                self.tapped = Some(std::time::Instant::now());
                if !self.menu.close() {
                    self.tapped_row = None;
                    self.fill_menu(theme, snap, here, map_ord);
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

#[cfg(test)]
mod tests {
    use kb_domain::Snapshot;
    use kb_ui::{Input, UiState};

    use super::{Action, Crumbs};
    use crate::{layers, page::Nav};

    /// 双击地图名 = 改名：第一下开了下拉菜单，第二下按在地图名上时菜单盖着它，也要认出来。
    #[test]
    fn double_click_on_the_map_name_renames() {
        let theme = kb_theme::load(&[]).expect("内置主题");
        let (snap, mut st, mut nav, mut c) = (Snapshot::default(), UiState::default(), Nav::new(), Crumbs::default());
        let (win, d, area) = ([1600.0, 1000.0], 1.5, [400.0, 60.0, 1600.0, 1000.0]);
        let mut step = |c: &mut Crumbs, input: Input, k: usize| {
            let pass = layers::Pass { theme: &theme, input: &input, dpr: d, now: k as f64, reduced: true, win, search: None, zen: true, peek: false };
            let (_, out) = layers::run(&pass, &mut st, &mut nav, |ui| ui.layer(layers::CRUMBS, |ui| c.frame(ui, &theme, &snap, None, &[], false, area, d)));
            c.handle(&out.events, &theme, &snap, None, &Default::default())
        };
        step(&mut c, Input::default(), 0);
        let p = Some(kb_ui::geom::centre(c.first_rect));
        let hover = || Input { pointer: p, ..Default::default() };
        let press = || Input { pointer: p, pressed: true, down: true, ..Default::default() };
        let release = || Input { pointer: p, released: true, ..Default::default() };
        let mut got = Vec::new();
        for (k, i) in [hover(), press(), release(), hover(), press(), release(), hover()].into_iter().enumerate() {
            got.extend(step(&mut c, i, k + 1));
        }
        assert!(c.menu_open() || got.iter().any(|a| matches!(a, Action::Rename)), "第一下应开菜单");
        assert!(got.iter().any(|a| matches!(a, Action::Rename)), "双击地图名没进改名");

        // 菜单开着放了好一会儿，再双击地图名：第一下收起菜单（不算改名），第二下才是改名。
        let mut c = Crumbs::default();
        step(&mut c, Input::default(), 10);
        for (k, i) in [hover(), press(), release(), hover()].into_iter().enumerate() {
            assert!(step(&mut c, i, k + 11).is_none());
        }
        assert!(c.menu_open(), "单击应开菜单");
        std::thread::sleep(crate::interact::DOUBLE_CLICK + std::time::Duration::from_millis(50));
        let mut got = Vec::new();
        for (k, i) in [press(), release(), hover(), press(), release(), hover()].into_iter().enumerate() {
            got.push(step(&mut c, i, k + 20));
        }
        assert!(got[..2].iter().all(Option::is_none), "菜单开着时单击地图名不该改名");
        assert!(got.iter().any(|a| matches!(a, Some(Action::Rename))), "菜单开着时双击地图名没进改名");
    }

    /// 下拉菜单里双击一张地图的那一行：单击换地图、菜单不收，双击就在那一行上改名。
    #[test]
    fn double_click_on_a_menu_row_renames_that_map() {
        let theme = kb_theme::load(&[]).expect("内置主题");
        let (snap, mut st, mut nav, mut c) = (Snapshot::default(), UiState::default(), Nav::new(), Crumbs::default());
        let (win, d, area) = ([1600.0, 1000.0], 1.5, [400.0, 60.0, 1600.0, 1000.0]);
        let mut step = |c: &mut Crumbs, input: Input, k: usize| {
            let pass = layers::Pass { theme: &theme, input: &input, dpr: d, now: k as f64, reduced: true, win, search: None, zen: true, peek: false };
            let (_, out) = layers::run(&pass, &mut st, &mut nav, |ui| ui.layer(layers::CRUMBS, |ui| c.frame(ui, &theme, &snap, None, &[], false, area, d)));
            c.handle(&out.events, &theme, &snap, None, &Default::default())
        };
        let click = |p| [Input { pointer: p, ..Default::default() }, Input { pointer: p, pressed: true, down: true, ..Default::default() }, Input { pointer: p, released: true, ..Default::default() }];
        step(&mut c, Input::default(), 0);
        let mut k = 1;
        for i in click(Some(kb_ui::geom::centre(c.first_rect))) {
            step(&mut c, i, k);
            k += 1;
        }
        step(&mut c, Input::default(), k);
        let row = c.menu.row_rect(0, 0).expect("菜单该开着");
        let mut got = Vec::new();
        for i in click(Some(kb_ui::geom::centre(row))).into_iter().chain(click(Some(kb_ui::geom::centre(row)))) {
            k += 1;
            got.extend(step(&mut c, i, k));
        }
        assert!(matches!(got[..], [Action::Main]), "第一下该是换到主地图：{got:?}");
        assert!(c.menu_open(), "点了行菜单不该收");
        assert!(matches!(c.renaming, Some((None, _, Some((0, 0))))), "双击那一行没在那一行上改名");
    }

    /// 第一格改名期间单击/双击第一格不得弹出菜单或重进改名，且 flush 会保存已改动的新名字。
    #[test]
    fn first_cell_rename_ignores_clicks_and_flushes_draft() {
        let theme = kb_theme::load(&[]).expect("内置主题");
        let (snap, mut st, mut nav, mut c) = (Snapshot::default(), UiState::default(), Nav::new(), Crumbs::default());
        let (win, d, area) = ([1600.0, 1000.0], 1.5, [400.0, 60.0, 1600.0, 1000.0]);
        let mut step = |c: &mut Crumbs, input: Input, k: usize| {
            let pass = layers::Pass { theme: &theme, input: &input, dpr: d, now: k as f64, reduced: true, win, search: None, zen: true, peek: false };
            let (_, out) = layers::run(&pass, &mut st, &mut nav, |ui| ui.layer(layers::CRUMBS, |ui| c.frame(ui, &theme, &snap, None, &[], false, area, d)));
            c.handle(&out.events, &theme, &snap, None, &Default::default())
        };
        step(&mut c, Input::default(), 0);
        c.rename(None, "旧地图".into());
        if let Some((_, e, _)) = c.renaming.as_mut() {
            e.text = "新名字".into();
        }
        let p = Some(kb_ui::geom::centre(c.first_rect));
        let click = || [Input { pointer: p, ..Default::default() }, Input { pointer: p, pressed: true, down: true, ..Default::default() }, Input { pointer: p, released: true, ..Default::default() }];
        for (k, i) in click().into_iter().chain(click()).enumerate() {
            assert!(step(&mut c, i, k + 1).is_none());
        }
        assert!(!c.menu_open(), "改名期间点第一格不应打开菜单");
        assert_eq!(c.renaming.as_ref().map(|(_, e, _)| e.text.as_str()), Some("新名字"));

        c.flush();
        assert_eq!(c.take_renamed(), Some((None, "新名字".to_string())));
    }
}
