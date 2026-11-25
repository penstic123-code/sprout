//! 白板右上角的工具条（kb-ui 画）：搜索框、树状图切换和聚焦按钮；聚焦时下面多一行：返回、层数、关系筛选。
//! 搜索有结果时框下面列出来。只摆控件、把点了什么变成意图，状态在 search.rs、spotlight.rs、tree_view.rs。
//! 搜索框里打字走 egui 输入框（search_field：框由 kb-ui 画，egui 只打字）。

use kb_domain::Id;
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, UiState, id::Id as UiId};

use crate::{
    egui_layer::{bare, line_field},
    search::Search,
    spotlight::{FILTERS, Here, Spotlight},
    tree_view::TreeView,
};

/// 状态句显示多久。
const NOTICE_SHOWN: std::time::Duration = std::time::Duration::from_secs(12);

pub enum Intent {
    /// 跳到这个节点（选中、相机移过去）。
    Pick(Id),
    /// 聚焦按钮：没在聚焦就聚焦选中的卡，在聚焦就退出。
    Focus,
    Back,
    Depth(usize),
    Filter(usize),
}

#[derive(Default)]
pub struct Bar {
    pub search: Search,
    pub spot: Spotlight,
    pub tree: TreeView,
    /// 白板的当前空间（poll 时记下）。
    space: Option<Id>,
    pub ui: UiState,
    /// 一句安静的状态（例如数据库重建后"白板位置已丢失"）和显示开始的时刻；过一会儿自己消失。
    pub notice: Option<(String, std::time::Instant)>,
    /// 上一帧控件占的地方：落在这里的鼠标不给白板。
    pub hits: Vec<Rect>,
}

fn id(name: &str) -> UiId {
    UiId::new("board_bar").part(name)
}

impl Bar {
    /// 每帧一次：取后台排好的聚焦一圈和树状图位置，树状图开着且依据变了就重排。
    pub fn poll(&mut self, snap: &std::sync::Arc<kb_domain::Snapshot>, theme: &Theme, here: Here) {
        self.space = here.0;
        self.spot.poll(here.0);
        self.tree.sync(snap, theme, here);
    }

    /// 白板这一帧按哪份临时位置画：聚焦压在树状图上面，退出聚焦回到树状图。
    pub fn view(&self) -> Option<&kb_scene::ui::Focus> {
        self.spot.view().or_else(|| self.tree.view(self.space))
    }

    /// 树状图里每个实例画在哪（相机进出框按画出来的位置换坐标系，camera.rs）。
    pub fn shown(&self) -> Option<&std::collections::HashMap<Id, [f64; 2]>> {
        self.tree.view(self.space).map(|f| &f.at)
    }

    /// 后台还在排：界面继续画，结果到了那帧换上。
    pub fn busy(&self) -> bool {
        self.spot.busy() || self.tree.busy()
    }

    pub fn over(&self, p: [f64; 2]) -> bool {
        let p = [p[0] as f32, p[1] as f32];
        self.hits.iter().any(|r| p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3])
    }

    /// 摆控件；返回搜索框里打字的位置（交给 egui）。can_focus：有一张选中的卡。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, win: [f32; 2], d: f32, can_focus: bool) -> Rect {
        let bar = theme.ui_style("board_bar", &[]);
        let (gap, [w, h]) = (bar.padding * d, [bar.size[0] * d, bar.size[1] * d]);
        let btn = ui.size("icon_button").map(|v| v * d);
        let right = win[0] - gap;
        let fbtn = [right - btn[0], gap + (h - btn[1]) / 2.0, right, gap + (h + btn[1]) / 2.0];
        let tbtn = [fbtn[0] - gap - btn[0], fbtn[1], fbtn[0] - gap, fbtn[3]];
        let frame = [tbtn[0] - gap - w, gap, tbtn[0] - gap, gap + h];
        ui.surface(id("search"), frame, "input");
        let pad = theme.ui_style("input", &[]).padding * d;
        let text = [frame[0] + pad, frame[1], frame[2] - pad, frame[3]];
        if self.search.query.is_empty() {
            ui.label(text, "搜索…", "input_hint");
        }
        if let Some((text, since)) = &self.notice {
            if since.elapsed() < NOTICE_SHOWN {
                ui.label([frame[0], frame[3] + gap / 2.0, frame[2], frame[3] + gap / 2.0 + h], text, "input_hint");
            } else {
                self.notice = None;
            }
        }
        let active = self.spot.active();
        ui.icon_button(id("focus"), fbtn, Icon::Focus, Flags { selected: active, disabled: self.tree.on || (!active && !can_focus) });
        ui.icon_button(id("tree"), tbtn, Icon::Tree, Flags { selected: self.tree.on, disabled: false });
        self.hits = vec![frame, tbtn, fbtn];
        let mut below = frame[3] + gap;
        if active {
            // 返回、层数（1 / 2）、关系筛选，排在搜索框下面一行。
            let row = [frame[0], below, right, below + btn[1]];
            let back = [row[0], row[1], row[0] + btn[0], row[3]];
            ui.icon_button(id("back"), back, Icon::ChevronLeft, Flags::default());
            let tabs = [back[2] + gap, row[1], back[2] + gap + btn[0] * 2.0, row[3]];
            ui.tabs(id("depth"), tabs, &["1", "2"], self.spot.depth.saturating_sub(1));
            let menu = [tabs[2] + gap, row[1], row[2], row[3]];
            let names: Vec<&str> = FILTERS.iter().map(|(n, _)| *n).collect();
            ui.menu(id("filter"), menu, &names, Some(self.spot.filter), false);
            self.hits.push(row);
            below = row[3] + gap;
        }
        if !self.search.hits.is_empty() {
            let list = theme.ui_style("search_results", &[]);
            let row_h = theme.ui_style("list_item", &[]).size[1] * d;
            let inner = list.padding * d;
            let height = (row_h * self.search.hits.len() as f32 + inner * 2.0).min(list.size[1] * d);
            let r = [frame[0], below, frame[2], below + height];
            ui.surface(id("results_bg"), r, "search_results");
            let hits = &self.search.hits;
            ui.list(id("results"), [r[0] + inner, r[1] + inner, r[2] - inner, r[3] - inner], hits.len(), None, &|i| hits[i].1.clone());
            self.hits.push(r);
        }
        text
    }

    /// 这一帧的控件事件 → 意图。
    pub fn handle(&mut self, events: &[Event]) -> Vec<Intent> {
        events
            .iter()
            .filter_map(|e| match *e {
                Event::Clicked(i) if i == id("focus") => Some(Intent::Focus),
                Event::Clicked(i) if i == id("tree") => {
                    // 树状图和聚焦不同时开（临时位置各排各的，不做同步）。
                    self.spot.exit();
                    self.tree.toggle();
                    None
                }
                Event::Clicked(i) if i == id("back") => Some(Intent::Back),
                Event::Picked(i, n) if i == id("depth") => Some(Intent::Depth(n + 1)),
                Event::Picked(i, n) if i == id("filter") => Some(Intent::Filter(n)),
                Event::Picked(i, n) if i == id("results") => self.search.hits.get(n).map(|h| Intent::Pick(h.0)),
                _ => None,
            })
            .collect()
    }
}

/// 搜索框里打字的那一行（egui）：rect 是 frame 返回的位置。grab：这一帧把键盘焦点给它（Ctrl+F）。按 Esc 清空。
pub fn search_field(ctx: &egui::Context, text: &mut String, rect: Rect, theme: &Theme, dpr: f32, grab: bool) {
    let resp = line_field(ctx, "board-search-area", rect, theme, dpr, |ui, size| ui.add_sized(size, bare(egui::TextEdit::singleline(text)).id(egui::Id::unique("board-search"))));
    if grab {
        resp.request_focus();
    }
    if resp.has_focus() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        text.clear();
    }
}
