//! 聊天栏怎么摆（用 kb-ui 画）：顶上一行（会话标题、状态标记、新对话 / 设置 / 收起），中间消息列表，
//! 底下输入框（框由 kb-ui 画，字由 egui 打在框里）和发送 / 停止按钮；设置开着时消息列表上面盖一块小面板。
//! 收起后只剩左上角一个展开按钮。尺寸全取主题 [ui.chat*]、[ui.input]；这里只做摆放，点了什么由 mod.rs 处理。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{
    ChatItem, Flags, Icon, Id, Measure, Ui,
    layout::{self, Axis, Item, Stack},
};

use super::{ChatPane, model::{self, Entry}};

/// 各控件的 id（mod.rs 按它们认事件）。
pub fn id(name: &str) -> Id {
    Id::new(name).part("chat")
}

/// egui 输入框该放在哪（物理像素）：消息草稿、密钥。
#[derive(Default)]
pub struct Fields {
    pub draft: Option<Rect>,
    pub key: Option<Rect>,
}

/// 画整个聊天栏。返回 egui 输入框的位置；聊天栏占的地方登记进命中表（这些地方的鼠标不给白板）。
pub fn draw(ui: &mut Ui, pane: &mut ChatPane, theme: &Theme, win: [f32; 2], d: f32, snap: &kb_domain::Snapshot, proposals: &[kb_scene::ui::Proposed], art: &mut dyn FnMut(usize, [f32; 2]) -> Option<std::sync::Arc<Vec<kb_scene::draw::Prim>>>) -> Fields {
    let part = |n: &str| theme.ui_style(n, &[]);
    let chat = part("chat");
    // 聊天栏贴在导航栏右边。
    let x = ui.size("sidebar")[0];
    let side = [x, 0.0, x + chat.size[0] * d, win[1]];
    let mut fields = Fields::default();

    let ChatPane { entries, epoch, session, sessions, turn, draft, folded, settings, history, ai, status, measure, latest, links, draft_rows, .. } = pane;
    let busy = turn.is_some();
    let shell = ui.sidebar(id("side"), side, *folded, |ui, r| {
        let pad = chat.padding * d;
        let head_h = part("chat_head").size[1] * d;
        let btn = ui.size("chat_tool_button");
        let head = [r[0], r[1], r[2], r[1] + head_h];

        // 顶上一行：右边三个图标按钮，左边标题，标题和按钮之间是状态标记。
        let y = (head[1] + head[3] - btn[1]) / 2.0;
        let mut x = head[2] - pad / 2.0;
        for (name, icon) in [("fold", Icon::ChevronLeft), ("settings", Icon::Settings), ("history", Icon::History), ("new", Icon::Plus)] {
            x -= btn[0];
            let flags = Flags { selected: (name == "settings" && *settings) || (name == "history" && *history), disabled: false };
            ui.icon_button_as(id(name), [x, y, x + btn[0], y + btn[1]], icon, "chat_tool_button", flags);
        }
        let mark = status_mark(ai, status.as_ref());
        let st = part("chat_status");
        let mark_w = mark.as_deref().map_or(0.0, |m| measure.width(m, &theme.global.font, st.title.size, st.title.weight, st.title.tracking) * d);
        let title_end = x - mark_w - pad / 2.0;
        ui.label([head[0] + pad, head[1], title_end, head[3]], session.as_ref().map_or("", |s| s.title.as_str()), "chat_head");
        if let Some(m) = &mark {
            ui.label([title_end, head[1], x, head[3]], m, "chat_status");
        }

        // 底下：输入框和发送 / 停止。
        let input = part("input");
        let send = ui.size("chat_send");
        let ih = input.size[1] * d;
        // 框随行数向上长，到主题给的最多行数为止；发送钮留在最下面一行。
        let line = part("input").title.size * part("input").title.line_height * d;
        let rows = (*draft_rows).clamp(1, (part("input_draft").title.max_lines as u32).max(1));
        let frame = [r[0] + pad, r[3] - pad - ih - (rows - 1) as f32 * line, r[2] - pad, r[3] - pad];
        ui.surface(id("input"), frame, "input");
        let inset = (ih - send[1]) / 2.0;
        let sx = frame[2] - inset - send[0];
        let sbtn = [sx, frame[3] - ih + inset, frame[2] - inset, frame[3] - inset];
        let (icon, disabled) = if busy { (Icon::Stop, false) } else { (Icon::ArrowUp, draft.trim().is_empty()) };
        ui.icon_button_as(id("send"), sbtn, icon, "chat_send", Flags { selected: false, disabled });
        let top = frame[1] + (ih - line) / 2.0;
        let text = [frame[0] + input.padding * d, top, sx - inset, top + rows as f32 * line];
        if draft.is_empty() {
            ui.label([text[0], frame[3] - ih, text[2], frame[3]], if busy { "" } else { "继续问…" }, "input_hint");
        }
        fields.draft = Some(text);

        // 中间：消息列表。设置开着时面板在上面，列表从面板下面开始（不叠着，下面的预览卡点不到）。
        let mut list = [r[0] + pad, head[3], r[2] - pad, frame[1] - pad];
        if *settings {
            let (key, bottom) = settings_panel(ui, theme, list, d, ai);
            fields.key = Some(key);
            list[1] = bottom + pad;
        }
        if *history {
            let bottom = history_panel(ui, theme, list, d, sessions, session.as_ref());
            list[1] = bottom + pad;
        }
        // 角标：嵌入时的版本；改画最新版时写最新的版本号。
        let shown = |i: usize, rev: u64| if latest.contains(&i) { snap.rev } else { rev };
        let labels: Vec<String> = entries.iter().enumerate().map(|(i, e)| if let Entry::Canvas { rev, .. } = e { format!("第 {} 版", shown(i, *rev)) } else { String::new() }).collect();
        let tools: Vec<String> = entries.iter().map(|e| if let Entry::Tool { name, brief } = e { model::tool_line(name, brief.as_deref(), snap) } else { String::new() }).collect();
        let items: Vec<ChatItem> = entries
            .iter()
            .enumerate()
            .zip(labels.iter().zip(&tools))
            .map(|((i, e), (l, tool))| match e {
                Entry::User(t) => ChatItem::User(t),
                Entry::Ai(t) => ChatItem::Ai(t),
                Entry::Faint(t) => ChatItem::Faint(t),
                Entry::Tool { .. } => ChatItem::Faint(tool),
                Entry::Canvas { rev, .. } => ChatItem::Canvas { mark: l, stale: *rev < snap.rev, latest: latest.contains(&i) },
                Entry::Component { kind, .. } => ChatItem::Component { height: theme.component_style(kind, "").size[1] },
                Entry::Proposal { message, index, label } => ChatItem::Proposal { text: label, done: !proposals.iter().any(|p| p.key == (*message, *index)) },
            })
            .collect();
        // 预览面板在弹出层（kb-ui 登记它的矩形）：点它时落不到下面的链接上，和摆的先后无关。
        if let Some((title, body, from)) = links.preview(snap) {
            ui.link_preview(id("link-preview"), from, side, &title, &body, &mut *measure as &mut dyn Measure);
        }
        let find = |t: &str| links.find(t);
        ui.chat_list(id("list"), list, &items, *epoch, &kb_ui::Links { rev: links.print(), find: &find }, &mut *measure as &mut dyn Measure, art);
    });
    if shell[2] > shell[0] {
        ui.claim(shell);
    }
    if *folded {
        // 收起后：左上角一个展开按钮。
        let btn = ui.size("chat_tool_button");
        let m = chat.padding * d / 2.0;
        let r = [x + m, m, x + m + btn[0], m + btn[1]];
        ui.icon_button_as(id("unfold"), r, Icon::ChevronRight, "chat_tool_button", Flags::default());
        ui.claim(r);
    }
    fields
}

/// 角上的状态标记：假模型、设置出错、上一轮的问题（没有密钥、密钥无效、离线、超时）。正常时没有。
fn status_mark(ai: &super::AiInfo, status: Option<&kb_ai::Status>) -> Option<String> {
    use kb_ai::Status::*;
    if ai.error.is_some() {
        return Some("AI 不可用".into());
    }
    match status {
        Some(s @ (NoKey | BadKey | Offline | Timeout)) => return Some(s.to_string()),
        _ => {}
    }
    ai.fake.then(|| "假模型".into())
}

/// 设置面板：一行密钥（框里是 egui 的密码输入，旁边存 / 清），两行模型（聊天、例行活，菜单），一行每日整理的时间（菜单）。返回密钥输入框的位置和面板下边。
fn settings_panel(ui: &mut Ui, theme: &Theme, area: Rect, d: f32, ai: &super::AiInfo) -> (Rect, f32) {
    let menu = theme.ui_style("menu", &[]);
    let input = theme.ui_style("input", &[]);
    let m = menu.padding * d * 2.0;
    let row = input.size[1] * d;
    let rect = [area[0], area[1], area[2], area[1] + 4.0 * row + 5.0 * m];
    ui.surface(id("settings-panel"), rect, "menu");
    let btn = ui.size("chat_tool_button");
    let rows = layout::stack(rect, Stack { axis: Axis::Column, gap: m, padding: m }, &[Item::Fixed(row); 4]);

    let cells = layout::stack(rows[0], Stack { axis: Axis::Row, gap: m / 2.0, padding: 0.0 }, &[Item::Grow(1.0), Item::Fixed(btn[0]), Item::Fixed(btn[0])]);
    ui.surface(id("key-frame"), cells[0], "input");
    let key = [cells[0][0] + input.padding * d, cells[0][1], cells[0][2] - input.padding * d, cells[0][3]];
    let centered = |c: Rect| {
        let y = (c[1] + c[3] - btn[1]) / 2.0;
        [c[0], y, c[2], y + btn[1]]
    };
    ui.icon_button_as(id("key-save"), centered(cells[1]), Icon::Check, "chat_tool_button", Flags::default());
    ui.icon_button_as(id("key-clear"), centered(cells[2]), Icon::Close, "chat_tool_button", Flags { selected: false, disabled: ai.key_tail.is_none() });

    let h = ui.size("button")[1];
    let shown: Vec<String> = ai.choices.iter().map(|c| format!("聊天 {c}")).collect();
    let names: Vec<&str> = shown.iter().map(String::as_str).collect();
    let current = ai.choices.iter().position(|c| *c == ai.model);
    let y = (rows[1][1] + rows[1][3] - h) / 2.0;
    ui.menu(id("model"), [rows[1][0], y, rows[1][2], y + h], &names, current, false);

    let shown: Vec<String> = ai.choices.iter().map(|c| format!("例行 {c}")).collect();
    let names: Vec<&str> = shown.iter().map(String::as_str).collect();
    let current = ai.choices.iter().position(|c| *c == ai.routine);
    let y = (rows[2][1] + rows[2][3] - h) / 2.0;
    ui.menu(id("routine-model"), [rows[2][0], y, rows[2][2], y + h], &names, current, false);

    let times = crate::ai::organize_choices(&ai.organize);
    let shown: Vec<String> = times.iter().map(|t| if t.is_empty() { "整理 关闭".to_string() } else { format!("整理 {t}") }).collect();
    let names: Vec<&str> = shown.iter().map(String::as_str).collect();
    let current = times.iter().position(|t| *t == ai.organize);
    let y = (rows[3][1] + rows[3][3] - h) / 2.0;
    ui.menu(id("organize"), [rows[3][0], y, rows[3][2], y + h], &names, current, false);
    (key, rect[3])
}

/// 会话列表面板：新的在上，当前打开的高亮。返回面板下边。行数多时面板只到一半高（列表自己滚）。
fn history_panel(ui: &mut Ui, theme: &Theme, area: Rect, d: f32, sessions: &[kb_domain::Session], current: Option<&kb_domain::Session>) -> f32 {
    let row = ui.size("list_item")[1];
    let max = (area[3] - area[1]) / 2.0;
    let h = (sessions.len().max(1) as f32 * row + 2.0 * theme.ui_style("list", &[]).padding * d).min(max);
    let rect = [area[0], area[1], area[2], area[1] + h];
    let titles: Vec<String> = sessions.iter().rev().map(|s| if s.title.is_empty() { "新对话".to_string() } else { s.title.clone() }).collect();
    let selected = current.and_then(|c| sessions.iter().rev().position(|s| s.id == c.id));
    ui.list(id("sessions"), rect, titles.len(), selected, &|i| titles[i].clone());
    rect[3]
}
