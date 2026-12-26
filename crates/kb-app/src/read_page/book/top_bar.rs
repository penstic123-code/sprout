//! 阅读页顶栏：返回 · 书名路径 · 页码/跳页 · [A- A+] · [按摘录出卡] · 选中即摘 · 翻页模式 · 本书白板 · 目录 · 搜索（全是图标钮，名字悬停才出）。

use kb_scene::draw::{Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Ui};

use super::*;
use crate::{page_head, page_shell, read_page::epub_lay::{FONT_MAX, FONT_MIN}};

/// 顶栏各件的位置（屏幕像素）。
pub(super) struct Top {
    pub back: Rect,
    pub pages: Rect,
    pub font_down: Option<Rect>,
    pub font_up: Option<Rect>,
    pub ai_cards: Option<Rect>,
    pub pick: Rect,
    pub mode: Rect,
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
pub(super) fn place(theme: &Theme, d: f32, area: Rect, has_excerpts: bool, is_epub: bool) -> Top {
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
    let (search, toc, board, mode, pick) = (next(), next(), next(), next(), next());
    let ai_cards = has_excerpts.then(&mut next);
    let (font_up, font_down) = if is_epub { (Some(next()), Some(next())) } else { (None, None) };
    let leftmost = font_down.or(ai_cards).unwrap_or(pick);
    let [pw, ph] = theme.ui_style("read_pages", &[]).size.map(|v| v * d);
    let pages = [leftmost[0] - gap - pw, mid - ph / 2.0, leftmost[0] - gap, mid + ph / 2.0];
    let path_x = b[2] + theme.ui.page.bar_gap * d;
    Top { back: b, pages, font_down, font_up, ai_cards, pick, mode, board, toc, search, path: [path_x, mid], path_max: (pages[0] - gap).max(path_x), gap }
}

impl Reading {
    /// 画顶栏。current：现在读到第几页（0 = 没有）；total：总页数。
    pub(super) fn draw_top_bar(&mut self, ui: &mut Ui, theme: &Theme, snap: &kb_domain::Snapshot, t: &Top, current: u32, total: usize) {
        let r = &theme.ui.read;
        page_head::back(ui, theme, id("back"), t.back, &mut self.measure);
        ui.prims([Prim::Clip { rect: [t.path[0], t.back[1] - t.gap, t.path_max, t.back[3] + t.gap], radius: 0.0, corner: 1.0 }]);
        ui.path(t.path, &[&r.title, theme.shown_title(&self.book.title).0], false, &mut self.measure);
        ui.prims([Prim::Unclip]);
        if self.page_jump.is_some() {
            ui.surface(id("pages_input"), t.pages, "input");
        } else {
            let label = r.pages.replacen("{}", &current.to_string(), 1).replacen("{}", &total.to_string(), 1);
            ui.button_as(id("pages"), t.pages, None, &label, "read_pages", Flags { selected: false, disabled: total == 0 });
        }
        let draw_step = |ui: &mut Ui, bid: UiId, rc: Rect, text: &str, disabled: bool| {
            ui.button_as(bid, rc, None, "", "round_button", Flags { selected: false, disabled });
            ui.label_centered(rc, text, if disabled { "read_pages" } else { "round_button" });
        };
        if let Some(rc) = t.font_down {
            draw_step(ui, id("font_down"), rc, "A-", self.font_step <= FONT_MIN);
        }
        if let Some(rc) = t.font_up {
            draw_step(ui, id("font_up"), rc, "A+", self.font_step >= FONT_MAX);
        }
        if let Some(rc) = t.ai_cards {
            ui.icon_button_as(id("ai_cards"), rc, Icon::Spark, "round_button", Flags::default());
        }
        ui.icon_button_as(id("pick"), t.pick, Icon::Quote, "round_button", Flags { selected: self.pick, disabled: false });
        ui.icon_button_as(id("mode"), t.mode, Icon::Book, "round_button", Flags { selected: self.paged, disabled: false });
        ui.icon_button_as(id("board_open"), t.board, Icon::Board, "round_button", Flags { selected: !self.full, disabled: false });
        ui.icon_button_as(id("toc"), t.toc, Icon::Rows, "round_button", Flags { selected: self.toc_open, disabled: false });
        ui.icon_button_as(id("search"), t.search, Icon::Search, "round_button", Flags { selected: self.search.open, disabled: false });
        // 本书白板钮的名字就是当前目标白板的名字；情境「按摘录出卡」仅在书内已有摘录时出现；「A- / A+」仅在 EPUB 时出现。
        let board_label = self.target.label(snap).to_string();
        let mode_label = theme.toolbar.tag(if self.paged { "page_scroll" } else { "page_flip" });
        let mut tags = vec![
            (t.pick, theme.toolbar.tag("pick_take")),
            (t.mode, mode_label),
            (t.board, board_label.as_str()),
            (t.toc, theme.toolbar.tag("toc")),
            (t.search, theme.toolbar.tag("read_search")),
        ];
        if let Some(rc) = t.ai_cards {
            tags.push((rc, theme.toolbar.tag("ai_cards")));
        }
        if let Some(rc) = t.font_down {
            tags.push((rc, "缩小字号"));
        }
        if let Some(rc) = t.font_up {
            tags.push((rc, "放大字号"));
        }
        if self.page_jump.is_none() && total > 0 {
            tags.push((t.pages, "跳页"));
        }
        for (k, (rect, name)) in tags.into_iter().enumerate() {
            page_head::tag_below(ui, theme, id("top_tag").child(k), rect, name, &mut self.measure);
        }
    }
}
