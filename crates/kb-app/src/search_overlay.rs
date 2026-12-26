//! 搜索浮层（design/ui-redesign.md「搜索规矩」、restyle-v3 S4）：整窗盖一层桌面色蒙层，正中偏上一块面板——
//! 输入行（放大镜 + 一行大字）、一组"卡片"（组名 + 条数）、每条一行（内嵌色小块 + 标题 + 摘要，命中字加重）。
//! 版面只在 `geo` 一处算（kb-ui 画和 egui 打字用同一个输入行位置）；数都在主题 [ui.search*]。
//! 第二组"会话"（search_chat）排在卡片后面；上下键、当前条把两组当一列（先卡片后会话）。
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
    /// "区域"组的组名；没有区域行时为 None。
    area_group: Option<Rect>,
    /// "卡片"组的组名；没有卡片行时为 None。
    card_group: Option<Rect>,
    /// "会话"组的组名；没有会话行时为 None。
    chat_group: Option<Rect>,
    /// 先区域行，再卡片行，后会话行。
    rows: Vec<Rect>,
}

/// shown：（区域、卡片、会话）各列几条（`fit` 算出来的）。
fn geo(theme: &Theme, win: [f32; 2], d: f32, shown: (usize, usize, usize)) -> Geo {
    let (panel, input, group, row) = (theme.ui_style("search", &[]), theme.ui_style("search_input", &[]), theme.ui_style("search_group", &[]), theme.ui_style("search_row", &[]));
    let width = (panel.size[0] * d).min(win[0] - 2.0 * panel.padding * d);
    let (left, top) = ((win[0] - width) / 2.0, win[1] * theme.ui.search_at.top);
    let pad = input.padding * d;
    // 行比输入行窄一圈，行内容的左边正好和输入行的字对齐。
    let inset = pad - row.padding * d;
    let input_r = [left, top, left + width, top + input.size[1] * d];
    let icon = theme.ui_style("icon", &[]).size[0] * d;
    let text = [input_r[0] + pad + icon + pad / 2.0, input_r[1], input_r[2] - pad, input_r[3]];
    let (gh, h) = (group.size[1] * d, row.size[1] * d);
    let strip = |y: f32, h: f32| [left + inset, y, left + width - inset, y + h];
    let mut y = input_r[3];
    let mut rows = Vec::with_capacity(shown.0 + shown.1 + shown.2);
    let area_group = (shown.0 > 0).then(|| {
        let g = strip(y, gh);
        y = g[3];
        for i in 0..shown.0 {
            rows.push(strip(y + i as f32 * h, h));
        }
        y += shown.0 as f32 * h;
        g
    });
    let card_group = (shown.1 > 0).then(|| {
        let g = strip(y, gh);
        y = g[3];
        for i in 0..shown.1 {
            rows.push(strip(y + i as f32 * h, h));
        }
        y += shown.1 as f32 * h;
        g
    });
    let chat_group = (shown.2 > 0).then(|| {
        let g = strip(y, gh);
        y = g[3];
        for i in 0..shown.2 {
            rows.push(strip(y + i as f32 * h, h));
        }
        y += shown.2 as f32 * h;
        g
    });
    let bottom = if rows.is_empty() { input_r[3] } else { y + inset };
    Geo { panel: [left, top, left + width, bottom], input: input_r, text, area_group, card_group, chat_group, rows }
}

/// 放得下几条（区域、卡片、会话）：面板最高 `[ui.search]` size[1]，装不下的不显示（上下键也只在显示的几条里走）。
/// 三组并列：先给卡片和会话各预留组名加两行（有结果时），区域取剩余，再顺次给卡片和会话用完剩余空间。
fn fit(theme: &Theme, areas: usize, cards: usize, chats: usize) -> (usize, usize, usize) {
    let (panel, input, group, row) = (theme.ui_style("search", &[]), theme.ui_style("search_input", &[]), theme.ui_style("search_group", &[]), theme.ui_style("search_row", &[]));
    let room = panel.size[1] - input.size[1] - (input.padding - row.padding);
    let rows = |space: f32| (space / row.size[1]).floor().max(0.0) as usize;
    let res_cards = if cards > 0 { group.size[1] + row.size[1] * cards.min(2) as f32 } else { 0.0 };
    let res_chats = if chats > 0 { group.size[1] + row.size[1] * chats.min(2) as f32 } else { 0.0 };
    let na = if areas > 0 { rows(room - group.size[1] - res_cards - res_chats).min(areas) } else { 0 };
    let used_a = if na > 0 { group.size[1] + row.size[1] * na as f32 } else { 0.0 };
    let nc = if cards > 0 { rows(room - used_a - group.size[1] - res_chats).min(cards) } else { 0 };
    let used_c = if nc > 0 { group.size[1] + row.size[1] * nc as f32 } else { 0.0 };
    let nch = if chats > 0 { rows(room - used_a - used_c - group.size[1]).min(chats) } else { 0 };
    (na, nc, nch)
}

/// 行首图标按卡的种类；主题里没有专门图标的种类都用卡片图标。
fn kind_icon(kind: &str) -> Icon {
    match kind {
        "note" => Icon::Doc,
        "text" => Icon::Text,
        "book" | "source" | kb_domain::deck::KIND => Icon::Book,
        "excerpt" => Icon::Quote,
        "group" | "map" => Icon::Frame,
        _ => Icon::Cards,
    }
}

/// 画浮层（layers.rs 在导航之后、最高一层调用）；没开不画。
pub fn frame(ui: &mut Ui, p: &Pass, s: &Search) {
    if !s.open {
        return;
    }
    let (theme, d) = (p.theme, p.dpr);
    let shown = fit(theme, s.areas.len(), s.hits.len(), s.chats.len());
    let (g, na, nc) = (geo(theme, p.win, d, shown), shown.0, shown.1);
    let veil = [0.0, 0.0, p.win[0], p.win[1]];
    ui.pop(id("pop"), Some((veil, "search_veil")), |ui| {
        ui.claim(veil);
        ui.surface(id("panel"), g.panel, "search");
        ui.surface(id("input"), g.input, "search_input");
        let (icon, pad) = (theme.ui_style("icon", &[]).size[0] * d, theme.ui_style("search_input", &[]).padding * d);
        let at = [g.input[0] + pad, g.input[1], g.input[0] + pad + icon, g.input[3]];
        ui.icon(at, Icon::Search, "search_group");
        if let Some(r) = g.area_group {
            ui.label(r, &format!("白板  {}", s.areas.len()), "search_group");
        }
        if let Some(r) = g.card_group {
            let label = if s.connect_from.is_some() {
                format!("连接到卡片  {}", s.hits.len())
            } else if s.flashcards_only {
                format!("闪卡  {}", s.hits.len())
            } else if s.query.trim().is_empty() {
                format!("最近  {}", s.hits.len())
            } else {
                format!("卡片  {}", s.hits.len())
            };
            ui.label(r, &label, "search_group");
        }
        if let Some(r) = g.chat_group {
            ui.label(r, &format!("会话  {}", s.chats.len()), "search_group");
        }
        for (i, r) in g.rows.iter().enumerate() {
            let (title, fade, snippet, tag, tag_color, icon, row_id) = if i < na {
                let h = &s.areas[i];
                let (title, fade) = theme.shown_title(&h.title);
                (title, fade, h.snippet.as_str(), h.region.as_deref().unwrap_or(""), h.tag_color, Icon::Frame, id("area").child(i))
            } else if i < na + nc {
                let k = i - na;
                let h = &s.hits[k];
                let (title, fade) = theme.shown_title(&h.title);
                (title, fade, h.snippet.as_str(), h.region.as_deref().unwrap_or(""), h.tag_color, kind_icon(&h.kind), id("row").child(k))
            } else {
                let k = i - na - nc;
                let c = &s.chats[k];
                (if c.title.is_empty() { "对话" } else { c.title.as_str() }, 1.0, c.snippet.as_str(), "", None, Icon::Chat, id("chat").child(k))
            };
            let (tm, sm) = (marks(title, &s.query), marks(snippet, &s.query));
            ui.search_row(row_id, *r, icon, &Found { title, title_fade: fade, snippet, title_marks: &tm, snippet_marks: &sm, tag, tag_color }, i == s.sel);
        }
        // 点在面板外：收起（点面板里不算）。
        if p.input.pressed && p.input.pointer.is_some_and(|q| !(g.panel[0]..=g.panel[2]).contains(&q[0]) || !(g.panel[1]..=g.panel[3]).contains(&q[1])) {
            ui.emit(Event::Clicked(id("veil")));
        }
        g.panel
    });
}

/// 这一帧的控件事件：点蒙层收起，点某一条记成选中的（`Search::picked_area` / `picked` / `picked_chat`，intents.rs 去跳）。
pub fn handle(events: &[Event], s: &mut Search) {
    for e in events {
        match *e {
            Event::Clicked(i) if i == id("veil") => s.close(),
            Event::Clicked(i) => {
                if let Some(h) = (0..s.areas.len()).find(|k| i == id("area").child(*k)).and_then(|k| s.areas.get(k)) {
                    s.picked_area = Some(h.id);
                } else if let Some(h) = (0..s.hits.len()).find(|k| i == id("row").child(*k)).and_then(|k| s.hits.get(k)) {
                    s.picked = Some(h.id);
                } else if let Some(c) = (0..s.chats.len()).find(|k| i == id("chat").child(*k)).and_then(|k| s.chats.get(k)) {
                    s.picked_chat = Some(c.id);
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
    let (na, nc, nch) = fit(theme, s.areas.len(), s.hits.len(), s.chats.len());
    let shown = na + nc + nch;
    let key = |k| ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    let (down, up, enter, esc) = (key(egui::Key::ArrowDown), key(egui::Key::ArrowUp), key(egui::Key::Enter), key(egui::Key::Escape));
    let rect = geo(theme, win, dpr, (na, nc, nch)).text;
    let query = &mut s.query;
    let resp = line_field(ctx, "search-overlay-area", rect, theme, dpr, "search_input", |ui, size| ui.add_sized(size, bare(egui::TextEdit::singleline(query)).id(egui::Id::unique("search-overlay"))));
    crate::egui_layer::focus_once(&resp, &mut s.fresh);
    if esc {
        s.close();
    } else if enter {
        let sel = s.sel.min(shown.saturating_sub(1));
        if shown > 0 && sel < na {
            s.picked_area = Some(s.areas[sel].id);
        } else if shown > 0 && sel < na + nc {
            s.picked = Some(s.hits[sel - na].id);
        } else if shown > 0 {
            s.picked_chat = Some(s.chats[sel - na - nc].id);
        }
    } else if down || up {
        s.step(shown, down);
    }
}
