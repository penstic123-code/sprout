//! 面包屑（kb-ui 画，白板顶部、聊天栏右边）：进了哪些框，从根空间到当前框一行小字，层级之间一条细竖线。
//! 只摆控件、把点了哪一层变成意图；路径在 camera.rs。在根空间时不画（没有路可显示）。
//! 字和间距取主题已有的 `[ui.tab]`（字号、padding）、`[ui.divider]`（细线）、`[ui.board_bar]`（离窗口边、行高），
//! 当前这一层是选中的那一格（`tab_selected` 加下面那条墨线），没有框、没有底。

use kb_domain::{Id, Snapshot};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Measure as _, Ui, UiState, id::Id as UiId};

use crate::measure::Measure;

#[derive(Default)]
pub struct Crumbs {
    pub ui: UiState,
    measure: Measure,
    /// 上一帧占的地方：落在这里的鼠标不给白板。
    hits: Vec<Rect>,
}

fn id(level: usize) -> UiId {
    UiId::new("crumbs").child(level)
}

impl Crumbs {
    pub fn over(&self, p: [f64; 2]) -> bool {
        let p = [p[0] as f32, p[1] as f32];
        self.hits.iter().any(|r| p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3])
    }

    /// names：根空间到当前框每层的名字（只有根空间时为空）；left：白板露出来的左边（聊天栏右边，物理像素）。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, names: &[String], left: f32, d: f32) {
        self.hits.clear();
        if names.is_empty() {
            return;
        }
        let (bar, tab) = (theme.ui_style("board_bar", &[]), theme.ui_style("tab", &[]));
        let (gap, h) = (bar.padding * d, tab.size[1] * d);
        let top = gap + (bar.size[1] * d - h) / 2.0;
        let font = if tab.title.font.0.is_empty() { theme.global.font.as_str() } else { tab.title.font.0 };
        let last = names.len() - 1;
        let mut x = left + gap;
        for (level, name) in names.iter().enumerate() {
            if level > 0 {
                ui.divider([x, top + h / 4.0, x, top + h * 3.0 / 4.0]);
            }
            let w = self.measure.width(name, font, tab.title.size, tab.title.weight) * d + tab.padding * d * 2.0;
            let cell = [x, top, x + w, top + h];
            // 一格的标签页：当前层选中（墨线在下面），上面几层没选中、可点。
            ui.tabs(id(level), cell, &[name.as_str()], if level == last { 0 } else { 1 });
            self.hits.push(cell);
            x = cell[2];
        }
    }

    /// 点了哪一层（0 = 根空间）；点当前层不算。
    pub fn handle(&self, events: &[Event], depth: usize) -> Option<usize> {
        events.iter().find_map(|e| match *e {
            Event::Picked(i, 0) => (0..depth).find(|&level| i == id(level)),
            _ => None,
        })
    }
}

/// 面包屑每层的名字：根空间（路上第一个框所在区域的名字）、再是路上每个框的标题；在根空间（路径为空）时为空。
pub fn names(snap: &Snapshot, path: &[Id]) -> Vec<String> {
    let Some(first) = path.first() else { return Vec::new() };
    let inst = |id: &Id| snap.instances.binary_search_by_key(id, |i| i.id).ok().map(|k| &snap.instances[k]);
    let root = inst(first).and_then(|i| snap.regions.get(&i.region)).map(|r| r.name.clone()).unwrap_or_default();
    let titles = path.iter().map(|id| inst(id).and_then(|i| snap.nodes.get(&i.node)).map(|n| n.title.clone()).unwrap_or_default());
    std::iter::once(root).chain(titles).collect()
}
