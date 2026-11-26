//! 搜索浮层（design/ui-redesign.md「搜索规矩」、restyle-v3 S4）：整窗盖一层桌面色蒙层，正中偏上一块面板——
//! 输入行（放大镜 + 一行大字）、一组"卡片"（组名 + 条数）、每条一行（内嵌色小块 + 标题 + 摘要，命中字加重）。
//! 版面只在 `geo` 一处算（kb-ui 画和 egui 打字用同一个输入行位置）；数都在主题 [ui.search*]。
//! 没有"会话"组：搜会话的命令还没有（roadmap E6），等有了再加一组。
//! 键盘（上下键、回车、Esc）在 egui 那一趟里收（`field`），点蒙层、点条在 kb-ui 事件里收（`handle`）。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Found, Icon, Id, Ui};

use crate::{
    egui_layer::{bare, line_field},
    layers::Pass,
    search::{Search, marks},
};

fn id(name: &str) -> Id {
    Id::new("search").part(name)
}

/// 面板上各块的位置（物理像素）。
struct Geo {
    panel: Rect,
    input: Rect,
    /// 输入行里打字的那一段。
    text: Rect,
    group: Rect,
    rows: Vec<Rect>,
}

/// shown：要列几条（`fit` 算出来的）。
fn geo(theme: &Theme, win: [f32; 2], d: f32, shown: usize) -> Geo {
    let (panel, input, group, row) = (theme.ui_style("search", &[]), theme.ui_style("search_input", &[]), theme.ui_style("search_group", &[]), theme.ui_style("search_row", &[]));
    let width = (panel.size[0] * d).min(win[0] - 2.0 * panel.padding * d);
    let (left, top) = ((win[0] - width) / 2.0, panel.padding * d);
    let pad = input.padding * d;
    // 行比输入行窄一圈，行内容的左边正好和输入行的字对齐。
    let inset = pad - row.padding * d;
    let input_r = [left, top, left + width, top + input.size[1] * d];
    let icon = theme.ui_style("icon", &[]).size[0] * d;
    let text = [input_r[0] + pad + icon + pad / 2.0, input_r[1], input_r[2] - pad, input_r[3]];
    let group_r = [left + inset, input_r[3], left + width - inset, input_r[3] + if shown > 0 { group.size[1] * d } else { 0.0 }];
    let h = row.size[1] * d;
    let rows: Vec<Rect> = (0..shown).map(|i| [left + inset, group_r[3] + i as f32 * h, left + width - inset, group_r[3] + (i + 1) as f32 * h]).collect();
    let bottom = rows.last().map_or(group_r[3], |r| r[3] + inset);
    Geo { panel: [left, top, left + width, bottom], input: input_r, text, group: group_r, rows }
}

/// 放得下几条：面板最高 `[ui.search]` size[1]，装不下的不显示（上下键也只在显示的几条里走）。
fn fit(theme: &Theme, hits: usize) -> usize {
    let (panel, input, group, row) = (theme.ui_style("search", &[]), theme.ui_style("search_input", &[]), theme.ui_style("search_group", &[]), theme.ui_style("search_row", &[]));
    let inset = input.padding - row.padding;
    let room = panel.size[1] - input.size[1] - group.size[1] - inset;
    ((room / row.size[1]).floor().max(0.0) as usize).min(hits)
}

/// 画浮层（layers.rs 在导航之后、最高一层调用）；没开不画。
pub fn frame(ui: &mut Ui, p: &Pass, s: &Search) {
    if !s.open {
        return;
    }
    let (theme, d) = (p.theme, p.dpr);
    let g = geo(theme, p.win, d, fit(theme, s.hits.len()));
    let veil = [0.0, 0.0, p.win[0], p.win[1]];
    ui.surface(id("veil"), veil, "search_veil");
    ui.claim(veil);
    ui.surface(id("panel"), g.panel, "search");
    ui.surface(id("input"), g.input, "search_input");
    let (icon, pad) = (theme.ui_style("icon", &[]).size[0] * d, theme.ui_style("search_input", &[]).padding * d);
    let at = [g.input[0] + pad, g.input[1], g.input[0] + pad + icon, g.input[3]];
    ui.icon(at, Icon::Search, "search_group");
    if !g.rows.is_empty() {
        ui.label(g.group, &format!("卡片  {}", s.hits.len()), "search_group");
    }
    for (i, r) in g.rows.iter().enumerate() {
        let h = &s.hits[i];
        let (tm, sm) = (marks(&h.title, &s.query), marks(&h.snippet, &s.query));
        ui.search_row(id("row").child(i), *r, Icon::Cards, &Found { title: &h.title, snippet: &h.snippet, title_marks: &tm, snippet_marks: &sm }, i == s.sel);
    }
    // 点在面板外：收起（点面板里不算）。
    if p.input.pressed && p.input.pointer.is_some_and(|q| !(g.panel[0]..=g.panel[2]).contains(&q[0]) || !(g.panel[1]..=g.panel[3]).contains(&q[1])) {
        ui.emit(Event::Clicked(id("veil")));
    }
}

/// 这一帧的控件事件：点蒙层收起，点某一条记成选中的（`Search::picked`，intents.rs 去跳）。
pub fn handle(events: &[Event], s: &mut Search) {
    for e in events {
        match *e {
            Event::Clicked(i) if i == id("veil") => s.close(),
            Event::Clicked(i) => {
                if let Some(h) = (0..s.hits.len()).find(|k| i == id("row").child(*k)).and_then(|k| s.hits.get(k)) {
                    s.picked = Some(h.id);
                }
            }
            _ => {}
        }
    }
}

/// 输入行里打字（egui）和键盘：上下键换当前条，回车选它，Esc 收起。开着时键盘焦点一直在这里。
pub fn field(ctx: &egui::Context, s: &mut Search, theme: &Theme, win: [f32; 2], dpr: f32) {
    if !s.open {
        return;
    }
    let shown = fit(theme, s.hits.len());
    let key = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    let (down, up, enter, esc) = (key(egui::Key::ArrowDown), key(egui::Key::ArrowUp), key(egui::Key::Enter), key(egui::Key::Escape));
    let rect = geo(theme, win, dpr, shown).text;
    let query = &mut s.query;
    let resp = line_field(ctx, "search-overlay-area", rect, theme, dpr, "search_input", |ui, size| ui.add_sized(size, bare(egui::TextEdit::singleline(query)).id(egui::Id::unique("search-overlay"))));
    resp.request_focus();
    if esc {
        s.close();
    } else if enter {
        s.picked = s.hits.get(s.sel.min(shown.saturating_sub(1))).filter(|_| shown > 0).map(|h| h.id);
    } else if down || up {
        s.step(shown, down);
    }
}
