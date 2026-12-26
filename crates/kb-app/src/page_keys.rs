//! 编辑页的键盘和输入法：egui 只交来事件（全程序一条输入法路径，architecture.md 第 1 节），这里把它们换成 page_edit.rs 的操作。
//! 也告诉 egui 光标在哪，好让系统输入法的候选框跟着光标（egui-winit 按它开关输入法、放候选框）。

use std::collections::BTreeSet;

use egui::{Event, ImeEvent, Key, Modifiers};
use kb_domain::markdown_write::Inline;
use kb_scene::page::Slot;
use kb_text::{Move, Typesetter};

use crate::{ops::Request, page_edit::Session};

/// 键盘让这次编辑结束：Esc（只收光标）或撤销 / 重做（先收掉，库里的正文换了）。
pub enum End {
    Esc,
    Undo,
    Redo,
}

/// 这一帧的事件。head：标题那段字的排法；hits：`[[` 补全此刻列出的卡名；caret：光标的屏幕矩形（egui 的点）。
#[allow(clippy::too_many_arguments)]
pub fn keys(ctx: &egui::Context, s: &mut Session, ts: &mut Typesetter, slots: &[Slot], head: Option<&Slot>, folded: &BTreeSet<usize>, hits: &[String], caret: Option<egui::Rect>, now: f64, out: &mut Vec<Request>) -> Option<End> {
    // 编辑页 / 聚焦看接管本帧键盘：先清掉 egui 的焦点与 Tab / 方向键移焦标记，再把键盘和输入法事件取走，
    // 防止同帧后面画的聊天草稿框（chat/input.rs）被 Tab 抢到焦点或同步吃进同一批字和回车。
    crate::egui_layer::blur(ctx);
    if let Some(r) = caret {
        // 刚拿掉了组到一半的字（点到别处）：叫系统输入法也收掉，免得它接着组。
        let interrupt = std::mem::take(&mut s.interrupt);
        ctx.output_mut(|o| o.ime = Some(egui::output::IMEOutput { purpose: egui::IMEPurpose::Normal, rect: r, cursor_rect: r, should_interrupt_composition: interrupt }));
    }
    let events: Vec<Event> = ctx.input_mut(|i| {
        let mut taken = Vec::new();
        i.events.retain(|e| {
            let ours = matches!(e, Event::Text(_) | Event::Ime(_) | Event::Paste(_) | Event::Copy | Event::Cut | Event::Key { .. });
            if ours {
                taken.push(e.clone());
            }
            !ours
        });
        taken
    });
    for e in events {
        match e {
            Event::Text(t) => s.insert(ts, &t, now),
            Event::Ime(ImeEvent::Preedit { text, .. }) => s.preedit(ts, &text, now),
            Event::Ime(ImeEvent::Commit(t)) => s.insert(ts, &t, now),
            Event::Paste(t) => s.insert(ts, &t.replace("\r\n", "\n"), now),
            // 没选中东西时复制 / 剪切不动系统剪贴板。
            Event::Copy => copy(ctx, s),
            Event::Cut => {
                copy(ctx, s);
                s.cut(ts, now);
            }
            // 组字时按键归输入法；Ctrl+C / Ctrl+X 未经 egui-winit 转成 Copy / Cut 时同样接住。
            Event::Key { key: Key::C, pressed: true, modifiers, .. } if !s.composing() && modifiers.command && !modifiers.alt && !modifiers.shift => copy(ctx, s),
            Event::Key { key: Key::X, pressed: true, modifiers, .. } if !s.composing() && modifiers.command && !modifiers.alt && !modifiers.shift => {
                copy(ctx, s);
                s.cut(ts, now);
            }
            Event::Key { key, pressed: true, modifiers, .. } if !s.composing() => {
                if let Some(end) = key_down(s, ts, key, modifiers, slots, head, folded, hits, now, out) {
                    return Some(end);
                }
            }
            _ => {}
        }
    }
    None
}

fn copy(ctx: &egui::Context, s: &Session) {
    let text = s.selected();
    if !text.is_empty() {
        ctx.copy_text(text);
    }
}

#[allow(clippy::too_many_arguments)]
fn key_down(s: &mut Session, ts: &mut Typesetter, key: Key, m: Modifiers, slots: &[Slot], head: Option<&Slot>, folded: &BTreeSet<usize>, hits: &[String], now: f64, out: &mut Vec<Request>) -> Option<End> {
    // 补全开着：上下键选、回车 / Tab 写成双链、Esc 收起。
    if s.complete.is_some() && !hits.is_empty() {
        let n = hits.len();
        match key {
            Key::ArrowDown => s.pick = (s.pick + 1) % n,
            Key::ArrowUp => s.pick = (s.pick + n - 1) % n,
            Key::Enter | Key::Tab => s.choose(ts, &hits[s.pick.min(n - 1)], now),
            Key::Escape => s.complete = None,
            _ => return plain(s, ts, key, m, slots, head, folded, now, out),
        }
        return None;
    }
    plain(s, ts, key, m, slots, head, folded, now, out)
}

#[allow(clippy::too_many_arguments)]
fn plain(s: &mut Session, ts: &mut Typesetter, key: Key, m: Modifiers, slots: &[Slot], head: Option<&Slot>, folded: &BTreeSet<usize>, now: f64, out: &mut Vec<Request>) -> Option<End> {
    let (cmd, shift) = (m.command, m.shift);
    let mv = |m: Move| (m, shift);
    let step = match key {
        Key::ArrowLeft => Some(mv(if cmd { Move::WordLeft } else { Move::Left })),
        Key::ArrowRight => Some(mv(if cmd { Move::WordRight } else { Move::Right })),
        Key::ArrowUp => Some(mv(Move::Up)),
        Key::ArrowDown => Some(mv(Move::Down)),
        Key::Home => Some(mv(Move::LineStart)),
        Key::End => Some(mv(Move::LineEnd)),
        _ => None,
    };
    if let Some((m, extend)) = step {
        s.step(ts, m, extend, slots, head, folded, out);
        return None;
    }
    match key {
        Key::Tab => s.indent(ts, !shift, now),
        Key::Backspace => s.backspace(ts, now),
        Key::Delete => s.delete(ts, now),
        // 标题里回车：进正文。
        Key::Enter if s.on_title() => s.to_body(ts, slots, out),
        Key::Enter => s.enter(ts, shift, now),
        Key::Escape => return Some(End::Esc),
        Key::A if cmd => s.select_all(ts, slots, head, out),
        Key::B if cmd => s.toggle(ts, Inline::Strong, now),
        Key::I if cmd => s.toggle(ts, Inline::Emph, now),
        Key::E if cmd => s.toggle(ts, Inline::Code, now),
        Key::X if cmd && shift => s.toggle(ts, Inline::Strike, now),
        Key::Z if cmd && shift => return Some(End::Redo),
        Key::Z if cmd => return Some(End::Undo),
        Key::Y if cmd => return Some(End::Redo),
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{Id, Node, Snapshot, node::Status};
    use kb_scene::page::Doc;

    use super::*;

    fn session(body: &str) -> Session {
        let node = Node { id: Id::default(), kind: "note".into(), status: Status::Draft, title: "早停".into(), body: body.into(), aliases: Vec::new() };
        let snap = Snapshot { nodes: [(node.id, node)].into(), ..Snapshot::default() };
        let theme = kb_theme::load(&[]).unwrap();
        let doc = Arc::new(Doc::build(&snap, &theme, &kb_domain::Mentions::default(), Id::default(), None, Vec::new(), &mut |_| None).unwrap());
        Session::new(doc, 0)
    }

    fn key_ev(key: Key) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
    }

    /// 聚焦看 / 编辑页打字时按 Tab 或打字回车：焦点不挪进聊天草稿框，草稿框不跟着同步输入或发送。
    #[test]
    fn typing_does_not_leak_into_chat_draft() {
        let theme = kb_theme::load(&[]).unwrap();
        let ctx = egui::Context::default();
        let mut s = session("- 一\n- 二\n");
        let mut ts = Typesetter::default();
        let folded = BTreeSet::new();
        let mut draft = String::new();
        let rect = [10.0, 500.0, 260.0, 540.0];

        // 模拟：先在聊天框拿到焦点，再在卡片里按 Tab、打字、回车。
        let frames = [
            (true, Vec::new()),
            (false, vec![key_ev(Key::Tab)]),
            (false, vec![Event::Text("13123".into()), key_ev(Key::Enter)]),
            (false, vec![Event::Text("abc".into())]),
        ];
        for (i, (focus_chat, events)) in frames.into_iter().enumerate() {
            let mut raw = egui::RawInput::default();
            raw.events = events;
            let mut sent = false;
            let mut out = ctx.run_pass(raw, |ctx| {
                if i > 0 {
                    keys(ctx, &mut s, &mut ts, &[], None, &folded, &[], None, i as f64, &mut Vec::new());
                }
                (sent, _) = crate::chat::input::draft(ctx, &mut draft, rect, &theme, 1.0, focus_chat);
                if i > 0 {
                    crate::egui_layer::blur(ctx);
                }
            });
            out.textures_delta.clear();
            assert!(!sent, "第 {i} 帧聊天框不该触发发送");
        }
        assert!(draft.is_empty(), "聊天草稿框不应同步输入，实际得到: {draft:?}");
        assert!(ctx.memory(|m| m.focused()).is_none(), "egui 不应保留焦点在聊天框");
    }
}
