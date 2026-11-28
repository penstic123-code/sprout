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
    if let Some(r) = caret {
        // 刚拿掉了组到一半的字（点到别处）：叫系统输入法也收掉，免得它接着组。
        let interrupt = std::mem::take(&mut s.interrupt);
        ctx.output_mut(|o| o.ime = Some(egui::output::IMEOutput { purpose: egui::IMEPurpose::Normal, rect: r, cursor_rect: r, should_interrupt_composition: interrupt }));
    }
    let events = ctx.input(|i| i.events.clone());
    for e in events {
        match e {
            Event::Text(t) => s.insert(ts, &t, now),
            Event::Ime(ImeEvent::Preedit { text, .. }) => s.preedit(ts, &text, now),
            Event::Ime(ImeEvent::Commit(t)) => s.insert(ts, &t, now),
            Event::Paste(t) => s.insert(ts, &t.replace("\r\n", "\n"), now),
            Event::Copy => ctx.copy_text(s.selected()),
            Event::Cut => {
                ctx.copy_text(s.selected());
                s.cut(ts, now);
            }
            // 组字时按键归输入法。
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
        Key::A if cmd => s.select_all(),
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
