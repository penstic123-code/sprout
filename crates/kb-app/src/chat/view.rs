//! 聊天面板怎么摆（用 kb-ui 画）：浮在导航条下面、贴窗口左边的一块面板（layers.rs `chat_panel`）。顶上一行：会话名就是标题，
//! 后面一枚小箭头（点了打开过去的对话，盖住消息和输入框），右边两枚小圆钮（选取、收起），中间错误标记（离线、密钥无效）；头下一行状态行（假模型、整理时间）；中间消息列表；
//! 底下输入框（框由 kb-ui 画，字由 egui 打在框里）和发送 / 停止按钮，选取模式时换成操作条（已选 N 轮、做成白板、放进收集盒）；
//! 收起后只剩左下角一枚圆钮（layers.rs `chat_fab`，收集盒有待整理时角上一个黄点）。
//! 尺寸全取主题 [ui.chat*]、[ui.input]；这里只做摆放，点了什么由 mod.rs 处理。

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{
    Chip, ChatItem, Flags, Icon, Id, Measure, Ui,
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
    // 内边缘的抓手先于一切处理：拖着时这一帧就按手给的宽摆，面板不慢一拍（只保留鼠标形状变化，不画黑线与把手装饰）。
    let mut side = layers::chat_panel(theme, pane.side(theme).unwrap_or(0.0), win, d);
    if !pane.folded {
        let r = &theme.ui.chat_width;
        let before = pane.side(theme);
        let grip = ui.grip(id("grip"), layers::chat_grip(theme, side, d), r.double_secs, r.slop);
        pane.width_done |= grip.done;
        if grip.double {
            // 双击这条边：回默认宽（存盘同拖完）。
            pane.width = layers::chat_open(theme);
            pane.width_done = true;
        } else if let Some(x) = grip.x {
            // 拖过最窄继续拖：面板停在最窄，松手就收起（同"收起"钮）。
            let raw = (x - side[0]) / d;
            pane.width = Some(raw.clamp(r.min, r.max));
            let fold = raw < r.min - r.fold;
            pane.folded |= fold && grip.done;
        }
        // 面板宽变了多少记下来：白板页据此让露出来那块的中心点不动。
        if let (Some(a), Some(b)) = (before, pane.side(theme)) {
            pane.shift += b - a;
        }
        side = layers::chat_panel(theme, pane.side(theme).unwrap_or(0.0), win, d);
    }
    let candidates = pane.chip_ids();
    let mut fields = Fields::default();
    // 每条在不在选中的轮里（选取模式才有）。
    let pick: Option<Vec<bool>> = pane.picking.then(|| (0..pane.entries.len()).map(|i| pane.picked.contains(&pane.turn_of(i))).collect());

    let ChatPane { entries, epoch, session, sessions, turn, draft, folded, history, picking, picked, ai, status, measure, latest, links, draft_rows, inbox_count, shown, target, picker, suggested: asked, .. } = pane;
    shown.clear();
    let busy = turn.is_some();
    // 面板里内容的宽（星芒菜单的白板列表照它宽）；面板画了才知道。
    let mut body_w = 0.0;
    let shell = ui.panel(id("side"), side, "chat", *folded, |ui, r| {
        let pad = chat.padding * d;
        let head_h = part("chat_head").size[1] * d;
        let btn = ui.size("chat_tool_button");
        let head = [r[0] + pad, r[1] + pad / 2.0, r[2] - pad, r[1] + pad / 2.0 + head_h];

        // 顶上一行：右边两枚小圆钮（收起、选取），左边会话名 + 小箭头，中间状态点（有问题才出）。名字悬停才出。
        let y = (head[1] + head[3] - btn[1]) / 2.0;
        let mut x = head[2];
        for (name, icon, on) in [("fold", Icon::Panel, false), ("pick", Icon::Pick, *picking)] {
            let r = [x - btn[0], y, x, y + btn[1]];
            ui.icon_button_as(id(name), r, icon, "chat_tool_button", Flags { selected: on, disabled: false });
            named(ui, theme, id(name), r, &format!("chat_{name}"), &mut *measure as &mut dyn Measure);
            x -= btn[0] + pad / 2.0;
        }
        // 状态点：点了去设置（没有密钥、密钥无效、没装 Claude Code 都在那里改）；名字就是问题本身。
        let mark = status_mark(ai, status.as_ref());
        if let Some(m) = &mark {
            let r = [x - btn[0], y, x, y + btn[1]];
            ui.icon_button_as(id("status"), r, Icon::Settings, "chat_tool_button", Flags::default());
            named_as(ui, id("status"), r, m, &mut *measure as &mut dyn Measure);
            x -= btn[0] + pad / 2.0;
        }
        x += pad / 2.0;
        let title_end = x - pad / 2.0;
        let title = session.as_ref().map(|s| s.title.as_str()).filter(|t| !t.is_empty()).unwrap_or("新对话");
        ui.drop_title(id("history"), [head[0], head[1], title_end, head[3]], title, "chat_head", *history, &mut *measure as &mut dyn Measure);
        // 头下面的状态行：左边假模型，右边整理时间（点它 = 现在整理）。
        let status_row = [head[0], head[3], head[2], head[3] + part("chat_status").size[1] * d];
        status_line(ui, theme, status_row, ai, turn.is_none(), &mut *measure as &mut dyn Measure);
        let body = [head[0], status_row[3] + pad / 2.0, head[2], r[3] - pad];

        // 过去的对话：盖住消息和输入框。
        if *history {
            history_panel(ui, theme, body, d, sessions, session.as_ref());
            return;
        }

        // 底下：选取模式是操作条，否则是（选中的小片一排 +）输入框和发送 / 停止。
        let bottom_top = if *picking {
            pick_bar(ui, theme, body, d, picked.len())
        } else {
            let input = part("input");
            let frame_s = part("chat_input");
            let send = ui.size("chat_send");
            let ih = frame_s.size[1] * d;
            // 框随行数向上长，到主题给的最多行数为止；发送钮留在最下面一行。
            let line = input.title.line(d);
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
            // 输入框上方单独一行：最前面星芒片（目标白板，target.rs），后面接选中的小片（排版和画在 kb-ui chips.rs；标题从快照取，已不在的略过）。
            let data: Vec<(kb_domain::Id, (String, bool, Option<[f32; 4]>))> = candidates.iter().filter_map(|&i| model::chip_of(i, snap, theme).map(|c| (i, c))).collect();
            let chips: Vec<Chip> = data.iter().map(|(_, (title, frame, color))| Chip { title, frame: *frame, color: *color }).collect();
            *shown = data.iter().map(|(i, _)| *i).collect();
            let looks = ui.chip_looks();
            let (star_text, lit) = super::target::label(*target, snap);
            let star_w = kb_ui::star_chip_width(ui, &star_text, lit, &mut *measure as &mut dyn Measure);
            let lay = kb_ui::chips_layout(&looks, theme, (body[2] - body[0]) / d, &chips, true, false, star_w, &mut *measure as &mut dyn Measure);
            let chip_h = ui.size("chat_target")[1] / d;
            let y0 = frame[1] - looks.gap() * d - lay.h.max(chip_h) * d;
            picker.chip(ui, [body[0], y0, body[0] + star_w * d, y0 + chip_h * d], *target, snap);
            ui.draw_chips(id("chips"), [body[0], y0], &lay, &looks, &chips, true, 1.0);
            y0
        };
        body_w = body[2] - body[0];

        // 中间：消息列表。
        let list = [body[0], body[1], body[2], bottom_top - pad];
        // AI 建的卡 → 小条（卡名、区域名、区域色）；别的工具调用收起，不显示原始日志。演示条的板名也放在这里（title）。
        let cards: Vec<(String, String, Option<[f32; 4]>)> = entries
            .iter()
            .map(|e| match e {
                // 板名：认得出的白板按 kb-domain board.rs 取；演示板保留后不再是演示板，退回枢纽卡的标题。
                Entry::Demo { board, .. } => {
                    let name = kb_domain::board::space(snap, *board).map(|(_, n)| crate::board_picker::shown(&n).to_string()).or_else(|| snap.nodes.get(board).map(|n| n.title.clone())).unwrap_or_default();
                    (name, String::new(), None)
                }
                Entry::Tool { name, brief } if name == "create" => card_row(brief.as_deref(), snap, theme),
                _ => Default::default(),
            })
            .collect();
        // 整理结果小卡展开后的行：动过的卡里还在的（标题、所在区域、区域色）；已删的卡不列（数字仍是那一轮的记录），行带着它在 `cards` 里的序号。
        let result_rows: Vec<Vec<(usize, String, String, Option<[f32; 4]>)>> = entries
            .iter()
            .map(|e| match e {
                Entry::Result { cards, message, .. } if pane.result_open.contains(message) => cards.iter().enumerate().filter(|(_, c)| snap.nodes.contains_key(c)).map(|(k, c)| { let (t, r, col) = card_row(Some(&c.to_string()), snap, theme); (k, t, r, col) }).collect(),
                _ => Vec::new(),
            })
            .collect();
        let result_cards: Vec<Vec<kb_ui::CardRow>> = result_rows.iter().map(|v| v.iter().map(|(at, title, region, color)| kb_ui::CardRow { at: *at, title, region, color: *color }).collect()).collect();
        let result_text: Vec<String> = entries.iter().map(|e| if let Entry::Result { added, linked, .. } = e { format!("新增 {added} · 关联 {linked}") } else { String::new() }).collect();
        // AI 出的待收卡：每条现在在快照里的样子（还在的才有；全没了这条不画）。点钮时按序号找卡，所以记在 pane 上。
        let suggested: Vec<Vec<(kb_domain::Id, bool)>> = entries.iter().map(|e| if let Entry::Suggest(t) = e { model::suggest_rows(t, snap) } else { Vec::new() }).collect();
        *asked = suggested.clone();
        let suggest_titles: Vec<Vec<String>> = entries.iter().zip(&suggested).map(|(e, v)| if let Entry::Suggest(_) = e { v.iter().map(|(n, _)| snap.nodes.get(n).map(|n| n.title.clone()).unwrap_or_default()).collect() } else { Vec::new() }).collect();
        let suggest_rows: Vec<Vec<kb_ui::SuggestRow>> = suggested.iter().zip(&suggest_titles).map(|(v, t)| v.iter().zip(t).map(|((_, accepted), title)| kb_ui::SuggestRow { title, accepted: *accepted }).collect()).collect();
        // 用户那句话附着的选中：每条 Picks 条目的小片（标题从快照取）。
        let picked_data: Vec<Vec<(String, bool, Option<[f32; 4]>)>> = entries
            .iter()
            .map(|e| if let Entry::Picks(ids) = e { ids.iter().filter_map(|&i| model::chip_of(i, snap, theme)).collect() } else { Vec::new() })
            .collect();
        let picked_chips: Vec<Vec<Chip>> = picked_data.iter().map(|v| v.iter().map(|(title, frame, color)| Chip { title, frame: *frame, color: *color }).collect()).collect();
        // 演示条的片：讲到哪了（这一轮还在讲时，最后一条演示的最后一片是正在讲的）。
        let last_demo = entries.iter().rposition(|e| matches!(e, Entry::Demo { .. }));
        let steps: Vec<Vec<kb_ui::Step>> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| match e {
                Entry::Demo { steps, total, .. } => model::step_marks(steps.len(), *total, busy && Some(i) == last_demo)
                    .into_iter()
                    .enumerate()
                    .map(|(k, mark)| kb_ui::Step { title: steps.get(k).map_or("", |s| s.title.as_str()), mark })
                    .collect(),
                _ => Vec::new(),
            })
            .collect();
        let items: Vec<ChatItem> = entries
            .iter()
            .enumerate()
            .zip(&cards)
            .map(|((i, e), (title, region, color))| match e {
                Entry::User(t) => ChatItem::User(t),
                Entry::Ai(t) => ChatItem::Ai(t),
                Entry::Faint(t) => ChatItem::Faint(t),
                Entry::Tool { name, .. } if name == "create" => ChatItem::Card { title, region, color: *color },
                Entry::Demo { .. } => ChatItem::Demo { name: title, steps: &steps[i] },
                Entry::Tool { .. } => ChatItem::Hidden,
                Entry::Suggest(_) if suggest_rows[i].is_empty() => ChatItem::Hidden,
                Entry::Suggest(_) => ChatItem::Suggest(&suggest_rows[i]),
                Entry::Day(t) => ChatItem::Day(t),
                Entry::Picks(_) if picked_chips[i].is_empty() => ChatItem::Hidden,
                Entry::Picks(_) => ChatItem::Picks(&picked_chips[i]),
                Entry::Canvas { rev, .. } => ChatItem::Canvas { stale: *rev < snap.rev, latest: latest.contains(&i) },
                Entry::Component { kind, .. } => ChatItem::Component { height: theme.component_style(kind, "").size[1] },
                Entry::Result { message, .. } => ChatItem::Result { text: &result_text[i], rows: &result_cards[i], open: pane.result_open.contains(message), done: pane.reverted.contains(message) },
                Entry::Proposal { message, index, label } => ChatItem::Proposal { text: label, done: !pane.proposals.iter().any(|p| p.key == (*message, *index)) },
            })
            .collect();
        // 预览面板在弹出层（kb-ui 登记它的矩形）：点它时落不到下面的链接上，和摆的先后无关。
        if let Some((title, body, from)) = links.preview(snap) {
            ui.link_preview(id("link-preview"), from, side, &title, &body, &mut *measure as &mut dyn Measure);
        }
        let find = |t: &str| links.find(t);
        ui.chat_list(id("list"), list, r[2], &items, pick.as_deref(), *epoch, &kb_ui::Links { rev: links.print(), find: &find }, &mut *measure as &mut dyn Measure, art);
    });
    // 星芒菜单、白板列表压在消息上面（还在聊天这一层）。
    if !*folded && !*picking && !*history {
    }
    if shell[2] > shell[0] {
        ui.claim(shell);
        // 抓手有一半在面板外：那一半也归聊天这一层，指针不落到白板上。
        ui.claim(layers::chat_grip(theme, side, d));
    }
    if *folded {
        // 收起后：左下角一枚圆钮叫回；收集盒有待整理时角上一个黄点。
        let fab = layers::chat_fab(theme, win, d);
        ui.icon_button_as(id("unfold"), fab, Icon::Chat, "chat_fab", Flags::default());
        if inbox_count.is_some() {
            let (dot, s) = (part("chat_fab_dot"), ui.size("chat_fab_dot"));
            let m = dot.padding * d;
            ui.surface(id("unfold-dot"), [fab[2] - m - s[0], fab[1] + m, fab[2] - m, fab[1] + m + s[1]], "chat_fab_dot");
        }
        ui.claim(fab);
    }
    fields
}

/// 一张卡在聊天里的小条要显示的：（卡名，所在区域名，区域色）。brief 是卡片 id 或标题（`model::card_ref`）。
fn card_row(brief: Option<&str>, snap: &kb_domain::Snapshot, theme: &Theme) -> (String, String, Option<[f32; 4]>) {
    let (title, region) = model::card_ref(brief, snap);
    let name = region.and_then(|r| snap.regions.get(&r)).map(|r| crate::board_picker::shown(&r.name).to_string()).unwrap_or_default();
    (title, name, region.and_then(|r| crate::region_color::solid(theme, snap, r)).map(|c| c.0))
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
        Some(s @ (NoKey | BadKey | Offline | Timeout | NoCli | CliLogin | CliLimit)) => return Some(s.to_string()),
        _ => {}
    }
    None
}

/// 状态行：左边假模型标记，右边每日整理的时刻（设置里关了就没有）：钟 + 时间是一颗钮，点了现在整理（整理在跑时点不动）。
/// 待整理数和托盘入口在白板工具条的收集盒钮上（toolbar.rs）。
fn status_line(ui: &mut Ui, theme: &Theme, row: Rect, ai: &super::AiInfo, idle: bool, measure: &mut dyn Measure) {
    if ai.fake {
        ui.label(row, "假模型", "chat_status");
    }
    if !ai.organize.is_empty() {
        let w = ui.labelled_width("chat_organize", &ai.organize);
        let r = [row[2] - w, row[1], row[2], row[3]];
        ui.button_as(id("organize"), r, Some(Icon::History), &ai.organize, "chat_organize", Flags { selected: false, disabled: !idle });
        named(ui, theme, id("organize"), r, "chat_organize", measure);
    }
}

/// 钮 hot 悬停时在它下面出主题 `[toolbar] tags` 里 key 的名字。
fn named(ui: &mut Ui, theme: &Theme, id: Id, hot: Rect, key: &str, m: &mut dyn Measure) {
    named_as(ui, id, hot, theme.toolbar.tag(key), m);
}

fn named_as(ui: &mut Ui, id: Id, hot: Rect, text: &str, m: &mut dyn Measure) {
    let tag = ui.size("toolbar_tag")[1];
    ui.hover_tag(id.part("tag"), hot, [(hot[0] + hot[2]) / 2.0, hot[3] + tag], text, "toolbar_tag", m);
}

/// 过去的对话：盖住 area（消息和输入框的地方）。顶上一颗"新对话"，下面会话列表，新的在上，当前打开的高亮（列表自己滚）；
/// 每日整理的系统会话单独在最底下一颗钮（不混在用户的对话里）。
fn history_panel(ui: &mut Ui, theme: &Theme, area: Rect, d: f32, sessions: &[kb_domain::Session], current: Option<&kb_domain::Session>) {
    let new = theme.ui_style("chat_new", &[]);
    let top = area[1] + new.size[1] * d;
    ui.button_as(id("new"), [area[0], area[1], area[2], top], Some(Icon::Plus), "新对话", "chat_new", Flags::default());
    let mut bottom = area[3];
    if model::system_session(sessions).is_some() {
        bottom -= new.size[1] * d;
        let current_is_system = current.is_some_and(|c| c.title == kb_domain::ORGANIZE_SESSION);
        ui.button_as(id("mine"), [area[0], bottom, area[2], area[3]], Some(Icon::History), theme.toolbar.tag("chat_mine"), "chat_new", Flags { selected: current_is_system, disabled: false });
        bottom -= new.padding * d;
    }
    let rect = [area[0], top + new.padding * d, area[2], bottom];
    let user = model::user_sessions(sessions);
    let titles: Vec<String> = user.iter().map(|s| if s.title.is_empty() { "新对话".to_string() } else { s.title.clone() }).collect();
    let selected = current.and_then(|c| user.iter().position(|s| s.id == c.id));
    ui.list(id("sessions"), rect, titles.len(), selected, &|i| titles[i].clone());
}
