//! AI 回答末尾沿用原来的白板图标。点一下自动放好，拖走时带着按下那一刻的回答和会话。
use kb_scene::draw::Point;
use kb_ui::{Event, Input};
use serde_json::{Value, json};

use super::{ChatPane, Entry, view};
use crate::cross_drop::Target;

pub(crate) struct Answer {
    at: Point,
    lifted: bool,
    question: Option<String>,
    args: Value,
}

impl Answer {
    pub(crate) fn request(mut self, target: Target, position: Option<Value>) -> Option<crate::ops::Request> {
        match target {
            Target::Board => {}
            Target::Place => self.args.as_object_mut()?.extend(position?.as_object()?.clone()),
            Target::Flash => {
                self.args["to"] = json!("inbox");
                self.args["flashcard"] = json!(true);
                if let Some(q) = self.question { self.args["turns"][0]["title"] = json!(q); }
            }
            Target::Inbox => self.args["to"] = json!("inbox"),
            _ => return None,
        }
        Some(crate::ops::Request::Keep(self.args))
    }
}

impl ChatPane {
    pub(super) fn answer_args(&self, i: usize) -> Option<Value> {
        let Entry::Ai(raw) = self.entries.get(i)? else { return None };
        if raw.trim().is_empty() { return None; }
        let mut args = json!({ "to": "here", "turns": [{ "ask": "", "answer": raw }] });
        if let Some(s) = &self.session { args["session"] = json!(s.id.to_string()); }
        Some(args)
    }

    pub(crate) fn carry_answer(&mut self, input: &Input, theme: &kb_theme::Theme, dpr: f32) -> bool {
        self.suppress_keep = false;
        if !input.down && !input.released { self.answer_drag = None; }
        let Some(drag) = self.answer_drag.as_mut() else { return false };
        if let Some(p) = input.pointer {
            drag.lifted |= crate::press::beyond(drag.at, p, theme, dpr);
        }
        drag.lifted
    }

    pub(crate) fn answer_drop(&mut self, events: &[Event], input: &Input) -> Option<(Answer, Point)> {
        if input.pressed && let Some(at) = input.pointer {
            self.answer_drag = events.iter().find_map(|event| {
                let Event::Picked(id, i) = *event else { return None };
                if id != view::id("list").part("lift_answer") { return None; }
                let args = self.answer_args(i)?;
                let question = self.entries[..i].iter().rev().find_map(|entry| match entry {
                    Entry::User(text) => Some(text.clone()),
                    _ => None,
                });
                Some(Answer { at, lifted: false, question, args })
            });
        }
        if !input.released { return None; }
        let drag = self.answer_drag.take().filter(|d| d.lifted)?;
        self.suppress_keep = true;
        Some((drag, input.pointer?))
    }
}
