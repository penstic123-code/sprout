//! 聊天面板怎么摆（用 kb-ui 画）：浮在导航条下面、贴窗口左边的一块面板（layers.rs `chat_panel`）。顶上一行：会话名就是标题，
//! 后面一枚小箭头（点了打开过去的对话，盖住消息和输入框），右边两枚小圆钮（选取、收起），中间错误标记（离线、密钥无效）；头下一行状态行（待整理数、假模型、整理时间）；中间消息列表；
//! 底下输入框（框由 kb-ui 画，字由 egui 打在框里）和发送 / 停止按钮，选取模式时换成操作条（已选 N 轮、做成白板、放进收集盒）；
//! 收起后只剩左下角一枚圆钮（layers.rs `chat_fab`，收集盒有待整理时角上一个黄点）。
//! 尺寸全取主题 [ui.chat*]、[ui.input]；这里只做摆放，点了什么由 mod.rs 处理。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{
    ChatItem, Flags, Icon, Id, Measure, Ui,
    layout::{self, Axis, Item, Stack},
};

use super::{ChatPane, model::{self, Entry}};
use crate::layers;

/// 各控件的 id（mod.rs 按它们认事件）。
pub fn id(name: &str) -> Id {
    Id::new(name).part("chat")
}

/// egui 输入框该放在哪（物理像素）：消息草稿。
#[derive(Default)]
pub struct Fields {
    pub draft: Option<Rect>,
}

/// 画整个聊天面板。返回 egui 输入框的位置；面板占的地方登记进命中表（这些地方的鼠标不给白板）。
pub fn draw(ui: &mut Ui, pane: &mut ChatPane, theme: &Theme, win: [f32; 2], d: f32, snap: &kb_domain::Snapshot, art: &mut dyn FnMut(usize, [f32; 2]) -> Option<std::sync::Arc<Vec<kb_scene::draw::Prim>>>) -> Fields {
    let part = |n: &str| theme.ui_style(n, &[]);
    let chat = part("chat");
    let side = layers::chat_panel(theme, win, d);
    let mut fields = Fields::default();
    // 每条在不在选中的轮里（选取模式才有）。
    let pick: Option<Vec<bool>> = pane.picking.then(|| (0..pane.entries.len()).map(|i| pane.picked.contains(&pane.turn_of(i))).collect());

    let ChatPane { entries, epoch, session, sessions, turn, draft, folded, history, picking, picked, ai, status, measure, latest, links, draft_rows, inbox_waiting, inbox_count, .. } = pane;
    let busy = turn.is_some();
    let shell = ui.panel(id("side"), side, "chat", *folded, |ui, r| {
        let pad = chat.padding * d;
        let head_h = part("chat_head").size[1] * d;
        let btn = ui.size("chat_tool_button");
        let head = [r[0] + pad, r[1] + pad / 2.0, r[2] - pad, r[1] + pad / 2.0 + head_h];

        // 顶上一行：右边两枚小圆钮（收起、选取），左边会话名 + 小箭头，中间状态标记。
        let y = (head[1] + head[3] - btn[1]) / 2.0;
        let mut x = head[2];
        for (name, icon, on) in [("fold", Icon::Panel, false), ("pick", Icon::Pick, *picking)] {
            ui.icon_button_as(id(name), [x - btn[0], y, x, y + btn[1]], icon, "chat_tool_button", Flags { selected: on, disabled: false });
            x -= btn[0] + pad / 2.0;
        }
        x += pad / 2.0;
        let mark = status_mark(ai, status.as_ref());
        let st = part("chat_status");
        let mark_w = mark.as_deref().map_or(0.0, |m| measure.width(m, &theme.global.font, st.title.size, st.title.weight, st.title.tracking) * d);
        let title_end = x - mark_w - pad / 2.0;
        let title = session.as_ref().map(|s| s.title.as_str()).filter(|t| !t.is_empty()).unwrap_or("新对话");
        ui.drop_title(id("history"), [head[0], head[1], title_end, head[3]], title, "chat_head", *history, &mut *measure as &mut dyn Measure);
        if let Some(m) = &mark {
            ui.label([title_end, head[1], x, head[3]], m, "chat_status");
        }
        // 头下面的状态行：左边待整理数 / 假模型，右边整理时间。
        let status_row = [head[0], head[3], head[2], head[3] + part("chat_status").size[1] * d];
        status_line(ui, theme, status_row, d, ai, *inbox_count, &mut *measure as &mut dyn Measure);
        let body = [head[0], status_row[3] + pad / 2.0, head[2], r[3] - pad];

        // 过去的对话：盖住消息和输入框。
        if *history {
            history_panel(ui, theme, body, d, sessions, session.as_ref());
            return;
        }

        // 底下：选取模式是操作条，否则是输入框和发送 / 停止。
        let bottom_top = if *picking {
            pick_bar(ui, theme, body, d, picked.len())
        } else {
            let input = part("input");
            let frame_s = part("chat_input");
            let send = ui.size("chat_send");
            let ih = frame_s.size[1] * d;
            // 框随行数向上长，到主题给的最多行数为止；发送钮留在最下面一行。
            let line = input.title.size * input.title.line_height * d;
            let rows = (*draft_rows).clamp(1, (part("input_draft").title.max_lines as u32).max(1));
            let frame = [body[0], body[3] - ih - (rows - 1) as f32 * line, body[2], body[3]];
            ui.surface(id("input"), frame, "chat_input");
            let inset = (ih - send[1]) / 2.0;
            let sx = frame[2] - inset - send[0];
            let sbtn = [sx, frame[3] - ih + inset, frame[2] - inset, frame[3] - inset];
            let (icon, disabled) = if busy { (Icon::Stop, false) } else { (Icon::ArrowUp, draft.trim().is_empty()) };
            ui.icon_button_as(id("send"), sbtn, icon, "chat_send", Flags { selected: false, disabled });
            let top = frame[1] + (ih - line) / 2.0;
            let text = [frame[0] + frame_s.padding * d, top, sx - inset, top + rows as f32 * line];
            if draft.is_empty() {
                ui.label([text[0], frame[3] - ih, text[2], frame[3]], if busy { "" } else { "记点什么…" }, "input_hint");
            }
            fields.draft = Some(text);
            frame[1]
        };

        // 中间：消息列表。
        let list = [body[0], body[1], body[2], bottom_top - pad];
        // 角标：嵌入时的版本；改画最新版时写最新的版本号。
        let shown = |i: usize, rev: u64| if latest.contains(&i) { snap.rev } else { rev };
        let labels: Vec<String> = entries.iter().enumerate().map(|(i, e)| if let Entry::Canvas { rev, .. } = e { format!("第 {} 版", shown(i, *rev)) } else { String::new() }).collect();
        // AI 建的卡 → 小条（卡名、区域名、区域色）；别的工具调用收起，不显示原始日志。
        let cards: Vec<(String, String, Option<[f32; 4]>)> = entries
            .iter()
            .map(|e| match e {
                Entry::Tool { name, brief } if name == "create" => {
                    let (title, region) = model::card_ref(brief.as_deref(), snap);
                    let name = region.and_then(|r| snap.regions.get(&r)).map(|r| r.name.clone()).unwrap_or_default();
                    (title, name, region.and_then(|r| theme.region_solid(snap.regions.get(&r)?.style.as_deref())).map(|c| c.0))
                }
                _ => Default::default(),
            })
            .collect();
        let items: Vec<ChatItem> = entries
            .iter()
            .enumerate()
            .zip(labels.iter().zip(&cards))
            .map(|((i, e), (l, (title, region, color)))| match e {
                Entry::User(t) => ChatItem::User(t),
                Entry::Ai(t) => ChatItem::Ai(t),
                Entry::Faint(t) => ChatItem::Faint(t),
                Entry::Tool { name, .. } if name == "create" => ChatItem::Card { title, region, color: *color },
                Entry::Tool { .. } => ChatItem::Hidden,
                Entry::Day(t) => ChatItem::Day(t),
                Entry::Canvas { rev, .. } => ChatItem::Canvas { mark: l, stale: *rev < snap.rev, latest: latest.contains(&i) },
                Entry::Component { kind, .. } => ChatItem::Component { height: theme.component_style(kind, "").size[1] },
                Entry::Proposal { message, index, label } => ChatItem::Proposal { text: label, done: !pane.proposals.iter().any(|p| p.key == (*message, *index)) },
            })
            .collect();
        // 预览面板在弹出层（kb-ui 登记它的矩形）：点它时落不到下面的链接上，和摆的先后无关。
        if let Some((title, body, from)) = links.preview(snap) {
            ui.link_preview(id("link-preview"), from, side, &title, &body, &mut *measure as &mut dyn Measure);
        }
        let find = |t: &str| links.find(t);
        ui.chat_list(id("list"), list, &items, pick.as_deref(), *epoch, &kb_ui::Links { rev: links.print(), find: &find }, &mut *measure as &mut dyn Measure, art);
    });
    if shell[2] > shell[0] {
        ui.claim(shell);
    }
    if *folded {
        // 收起后：左下角一枚圆钮叫回；收集盒有待整理时角上一个黄点。
        let fab = layers::chat_fab(theme, win, d);
        ui.icon_button_as(id("unfold"), fab, Icon::Chat, "chat_fab", Flags::default());
        if *inbox_waiting {
            let (dot, s) = (part("chat_fab_dot"), ui.size("chat_fab_dot"));
            let m = dot.padding * d;
            ui.surface(id("unfold-dot"), [fab[2] - m - s[0], fab[1] + m, fab[2] - m, fab[1] + m + s[1]], "chat_fab_dot");
        }
        ui.claim(fab);
    }
    fields
}

/// 选取模式的操作条（贴着 area 底边）：上一行"已选 N 轮"，下一行两颗平分的按钮。没选时按钮不能点。返回条的上边。
fn pick_bar(ui: &mut Ui, theme: &Theme, area: Rect, d: f32, n: usize) -> f32 {
    let bar = theme.ui_style("chat_pickbar", &[]);
    let btn_h = ui.size("chat_pick_button")[1];
    let (m, label_h) = (bar.padding * d, bar.size[1] * d);
    let rect = [area[0], area[3] - 2.0 * m - label_h - btn_h, area[2], area[3]];
    ui.surface(id("pickbar"), rect, "chat_pickbar");
    ui.label([rect[0], rect[1] + m, rect[2], rect[1] + m + label_h], &format!("已选 {n} 轮"), "chat_pickbar");
    let row = [rect[0] + m, rect[3] - m - btn_h, rect[2] - m, rect[3] - m];
    let cells = layout::stack(row, Stack { axis: Axis::Row, gap: m, padding: 0.0 }, &[Item::Grow(1.0), Item::Grow(1.0)]);
    let flags = Flags { selected: false, disabled: n == 0 };
    ui.button_as(id("keep-board"), cells[0], Some(Icon::Board), "做成白板", "chat_pick_button", flags);
    ui.button_as(id("keep-inbox"), cells[1], Some(Icon::Inbox), "放进收集盒", "chat_pick_button", flags);
    rect[1]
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
    None
}

/// 状态行：左边"● N 条待整理"（有数据才画）和假模型标记，右边每日整理的时刻（设置里关了就没有）。
fn status_line(ui: &mut Ui, theme: &Theme, row: Rect, d: f32, ai: &super::AiInfo, waiting: Option<u32>, measure: &mut dyn Measure) {
    let st = theme.ui_style("chat_status", &[]);
    let dot = theme.ui_style("chat_status_dot", &[]);
    let width = |m: &mut dyn Measure, t: &str| m.width(t, &theme.global.font, st.title.size, st.title.weight, st.title.tracking) * d;
    let mut x = row[0];
    if let Some(n) = waiting.filter(|&n| n > 0) {
        let (w, h) = (dot.size[0] * d, dot.size[1] * d);
        let cy = (row[1] + row[3]) / 2.0;
        ui.surface(id("status-dot"), [x, cy - h / 2.0, x + w, cy + h / 2.0], "chat_status_dot");
        x += w + dot.padding * d;
        let text = format!("{n} 条待整理");
        let tw = width(&mut *measure, &text);
        ui.label([x, row[1], row[2], row[3]], &text, "chat_status");
        // 点这一段叫出白板托盘（点按块盖在字上）。
        ui.button_as(id("tray"), [x - w - dot.padding * d, row[1], x + tw, row[3]], None, "", "inbox_hit", Flags::default());
        x += tw + 2.0 * dot.padding * d;
    }
    if ai.fake {
        ui.label([x, row[1], row[2], row[3]], "假模型", "chat_status");
    }
    if !ai.organize.is_empty() {
        let text = format!("整理 {}", ai.organize);
        let w = width(&mut *measure, &text);
        ui.label([row[2] - w, row[1], row[2], row[3]], &text, "chat_status");
    }
}

/// 过去的对话：盖住 area（消息和输入框的地方）。顶上一颗"新对话"，下面会话列表，新的在上，当前打开的高亮（列表自己滚）。
fn history_panel(ui: &mut Ui, theme: &Theme, area: Rect, d: f32, sessions: &[kb_domain::Session], current: Option<&kb_domain::Session>) {
    let new = theme.ui_style("chat_new", &[]);
    let top = area[1] + new.size[1] * d;
    ui.button_as(id("new"), [area[0], area[1], area[2], top], Some(Icon::Plus), "新对话", "chat_new", Flags::default());
    let rect = [area[0], top + new.padding * d, area[2], area[3]];
    let titles: Vec<String> = sessions.iter().rev().map(|s| if s.title.is_empty() { "新对话".to_string() } else { s.title.clone() }).collect();
    let selected = current.and_then(|c| sessions.iter().rev().position(|s| s.id == c.id));
    ui.list(id("sessions"), rect, titles.len(), selected, &|i| titles[i].clone());
}
