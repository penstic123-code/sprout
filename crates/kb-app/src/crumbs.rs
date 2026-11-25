//! 面包屑（kb-ui 画，白板顶部、聊天栏右边）：进了哪些框，从根空间到当前框一行小字，层级之间一条细竖线。
//! 只摆控件、把点了哪一层变成意图；路径在 camera.rs。在根空间时不画（没有路可显示）。
//! 纯文字，没有框、没有底、没有下划线：上面几层是 `[ui.crumb]`（淡、可点），当前层是 `[ui.crumb_current]`（墨色）；
//! 竖线是 `[ui.divider]`，和字一样高；离窗口边、行高跟 `[ui.board_bar]`（和搜索框在同一行）。

use kb_domain::{Id, Snapshot};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Measure as _, Ui, UiState, font_of, id::Id as UiId};

use crate::measure::Measure;

#[derive(Default)]
pub struct Crumbs {
    pub ui: UiState,
    measure: Measure,
    /// 上一帧占的地方：落在这里的鼠标不给白板。
    pub hits: Vec<Rect>,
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
        let Some(last) = names.len().checked_sub(1) else { return };
        let bar = theme.ui_style("board_bar", &[]);
        let mut x = left + bar.padding * d;
        for (level, name) in names.iter().enumerate() {
            let part = if level == last { "crumb_current" } else { "crumb" };
            let s = theme.ui_style(part, &[]);
            let h = s.size[1] * d;
            let top = bar.padding * d + (bar.size[1] * d - h) / 2.0;
            if level > 0 {
                // 竖线和一行字一样高，竖在两格中间。
                let line = s.title.size * s.title.line_height * d;
                ui.divider([x, top + (h - line) / 2.0, x, top + (h + line) / 2.0]);
            }
            let w = self.measure.width(name, font_of(&s.title, &theme.global.font), s.title.size, s.title.weight) * d + s.padding * d * 2.0;
            let cell = [x, top, x + w, top + h];
            if level == last {
                ui.label(cell, name, part);
            } else {
                ui.button_as(id(level), cell, None, name, part, Flags::default());
            }
            self.hits.push(cell);
            x = cell[2];
        }
    }

    /// 点了哪一层（0 = 根空间）；当前层不是按钮。
    pub fn handle(&self, events: &[Event], depth: usize) -> Option<usize> {
        events.iter().find_map(|e| match *e {
            Event::Clicked(i) => (0..depth).find(|&level| i == id(level)),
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
