//! 阅读页顶栏：返回 · 书名路径 · 页码 · 选中即摘 · 本书白板 · 目录 · 搜索（全是图标钮，名字悬停才出）。

use kb_scene::draw::{Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Ui};

use super::*;
use crate::{page_head, page_shell};

/// 顶栏各件的位置（屏幕像素）。
pub(super) struct Top {
    pub back: Rect,
    pub pages: Rect,
    pub pick: Rect,
    pub board: Rect,
    pub toc: Rect,
    pub search: Rect,
    /// 路径起点 [x, 中线 y]；路径最多画到哪（右边是页码）。
    pub path: [f32; 2],
    pub path_max: f32,
    /// 钮距。
    pub gap: f32,
}

/// 按书区 area 摆：钮从右缘往左排，页码在最左一钮的左边，路径在返回钮右边。
pub(super) fn place(theme: &Theme, d: f32, area: Rect) -> Top {
    let r = &theme.ui.read;
    let b = page_shell::back(theme, d);
    let w = b[2] - b[0];
    let gap = r.tool_gap * d;
    let mid = (b[1] + b[3]) / 2.0;
    let right_edge = area[2] - b[0];
    // 从右往左一枚接一枚。
    let mut at = right_edge;
    let mut next = || {
        let rc = [at - w, b[1], at, b[3]];
        at = rc[0] - gap;
        rc
    };
    let (search, toc, board, pick) = (next(), next(), next(), next());
    let [pw, ph] = theme.ui_style("read_pages", &[]).size.map(|v| v * d);
    let pages = [pick[0] - gap - pw, mid - ph / 2.0, pick[0] - gap, mid + ph / 2.0];
    let path_x = b[2] + theme.ui.page.bar_gap * d;
    Top { back: b, pages, pick, board, toc, search, path: [path_x, mid], path_max: (pages[0] - gap).max(path_x), gap }
}

impl Reading {
    /// 画顶栏。current：现在读到第几页（0 = 没有）；total：总页数。
    pub(super) fn draw_top_bar(&mut self, ui: &mut Ui, theme: &Theme, t: &Top, current: u32, total: usize) {
        let r = &theme.ui.read;
        page_head::back(ui, theme, id("back"), t.back, &mut self.measure);
        ui.prims([Prim::Clip { rect: [t.path[0], t.back[1] - t.gap, t.path_max, t.back[3] + t.gap], radius: 0.0, corner: 1.0 }]);
        ui.path(t.path, &[&r.title, theme.shown_title(&self.book.title).0], false, &mut self.measure);
        ui.prims([Prim::Unclip]);
        ui.label(t.pages, &r.pages.replacen("{}", &current.to_string(), 1).replacen("{}", &total.to_string(), 1), "read_pages");
        ui.icon_button_as(id("pick"), t.pick, Icon::Quote, "round_button", Flags { selected: self.pick, disabled: false });
        ui.icon_button_as(id("board_open"), t.board, Icon::Board, "round_button", Flags::default());
        ui.icon_button_as(id("toc"), t.toc, Icon::Rows, "round_button", Flags { selected: self.toc_open, disabled: false });
        ui.icon_button_as(id("search"), t.search, Icon::Search, "round_button", Flags { selected: self.search.open, disabled: false });
        // 本书白板钮的名字就是当前目标白板的名字。
        let board_label = self.target.label().to_string();
        for (k, (rect, name)) in [(t.pick, theme.toolbar.tag("pick_take")), (t.board, board_label.as_str()), (t.toc, theme.toolbar.tag("toc")), (t.search, theme.toolbar.tag("read_search"))].into_iter().enumerate() {
            page_head::tag_below(ui, theme, id("top_tag").child(k), rect, name, &mut self.measure);
        }
    }
}
