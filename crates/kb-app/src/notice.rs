//! 每次只说一件事。新回执带当次写入的 op 和卡片，切页、连拖或继续编辑都不会串到别的卡。
use std::time::{Duration, Instant};

use kb_scene::draw::{Rect, contains};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, id::Id as UiId};

use crate::float_window::Peek;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tail {
    Plain,
    Undo,
    Settings,
}

#[derive(Debug)]
pub struct Receipt {
    pub text: String,
    pub view: Option<Peek>,
    pub op: Option<String>,
}

impl Receipt {
    pub fn new(text: impl Into<String>, view: Option<Peek>, result: &serde_json::Value) -> Self {
        Self { text: text.into(), view, op: result["op"].as_str().map(str::to_owned) }
    }
}

pub enum Action {
    View(Peek),
    Undo(String),
}

struct Shown {
    receipt: Receipt,
    since: Instant,
    tail: Option<Tail>,
    hovering: bool,
}

#[derive(Default)]
pub struct Notice {
    shown: Option<Shown>,
    serial: usize,
}

fn id(name: &str) -> UiId {
    UiId::new("notice").part(name)
}

/// 操作提示和结果轮流用一个弹层，快速松手时不会有两行文字叠在一起淡出。
pub(crate) fn bubble() -> UiId {
    id("bubble")
}

fn clicked(events: &[Event], target: UiId) -> bool {
    events.iter().any(|e| matches!(e, Event::Clicked(i) if *i == target))
}

impl Notice {
    pub fn show(&mut self, text: impl Into<String>, undo: bool) {
        self.say(text, if undo { Tail::Undo } else { Tail::Plain });
    }

    pub fn say(&mut self, text: impl Into<String>, tail: Tail) {
        self.replace(Receipt { text: text.into(), view: None, op: None }, Some(tail));
    }

    pub fn saved(&mut self, receipt: Receipt) {
        self.replace(receipt, None);
    }

    fn replace(&mut self, receipt: Receipt, tail: Option<Tail>) {
        self.serial = self.serial.wrapping_add(1);
        self.shown = Some(Shown { receipt, tail, since: Instant::now(), hovering: false });
    }

    pub fn wake(&self, theme: &Theme) -> Option<Duration> {
        let s = self.shown.as_ref()?;
        (!s.hovering).then(|| s.hold(theme).saturating_sub(s.since.elapsed()))
    }

    pub fn undo_clicked(&mut self, events: &[Event]) -> bool {
        if self.shown.as_ref().and_then(|s| s.tail) == Some(Tail::Undo) && clicked(events, id("undo").child(self.serial)) {
            self.shown = None;
            return true;
        }
        false
    }

    pub fn settings_clicked(events: &[Event]) -> bool {
        clicked(events, id("settings"))
    }

    /// 按下后若被下一条回执替换，释放时旧按钮不应操作新卡。
    pub fn take_action(&mut self, events: &[Event]) -> Option<Action> {
        let s = self.shown.as_ref()?;
        let act = if clicked(events, id("view").child(self.serial)) {
            Action::View(s.receipt.view?)
        } else if clicked(events, id("revert").child(self.serial)) {
            Action::Undo(s.receipt.op.clone()?)
        } else {
            return None;
        };
        self.shown = None;
        Some(act)
    }

    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, strip: Rect, win: [f32; 2], d: f32, measure: &mut crate::measure::Measure) {
        let Some(s) = &mut self.shown else { return };
        if !s.hovering && s.since.elapsed() >= s.hold(theme) {
            self.shown = None;
            return;
        }
        let ns = theme.ui_style("notice", &[]);
        let (gap, h) = (ns.padding * d, ns.size[1] * d);
        let receipt = &s.receipt;
        let icon = match s.tail {
            Some(Tail::Undo) => Some((id("undo").child(self.serial), Icon::Undo)),
            Some(Tail::Settings) => Some((id("settings"), Icon::Settings)),
            _ => None,
        };
        let buttons = [
            receipt.view.map(|_| (id("view").child(self.serial), "查看")),
            receipt.op.as_ref().map(|_| (id("revert").child(self.serial), "撤销")),
        ];
        let (ib, bh) = (ui.size("icon_button"), ui.size("notice_action")[1]);
        let ap = theme.ui_style("notice_action", &[]).padding * d;
        let actions = buttons.into_iter().flatten().map(|(key, text)| (key, text, ui.text_width("notice_action", text) + ap * 2.0)).collect::<Vec<_>>();
        let bw = actions.iter().map(|a| a.2).sum::<f32>() + if icon.is_some() { ib[0] } else { 0.0 };
        let tw = ui.text_width("notice", &receipt.text);
        let width = (tw + gap * 2.0 + bw).min(ns.size[0] * d).min((win[0] - gap * 2.0).max(0.0));
        let (right, top, h) = if s.tail.is_none() {
            // 收在导航和页面首行之间，给收集盒的时间/主题切换和闪卡复习按钮留出操作区。
            let inset = theme.ui_style("nav_strip", &[]).padding * d;
            let right = ((strip[0] + strip[2] + width) / 2.0).min(win[0] - gap);
            (right, strip[3] + inset, bh + inset * 2.0)
        } else {
            (win[0] - gap, strip[3] + gap + h + gap / 2.0, h)
        };
        let row = [right - width, top, right, top + h];
        let y = top + h / 2.0;
        let hovering = bw > 0.0 && ui.input().pointer.is_some_and(|p| contains(row, p));
        if s.hovering && !hovering {
            s.since = Instant::now();
        }
        s.hovering = hovering;
        ui.pop(bubble(), None, |ui| {
            ui.surface(id("paper"), row, "notice");
            let mut x = right - bw - if actions.is_empty() { 0.0 } else { gap / 2.0 };
            ui.label([row[0], top, x + gap / 2.0, row[3]], &receipt.text, "notice");
            if let Some((key, glyph)) = icon {
                let r = [x, y - ib[1] / 2.0, right, y + ib[1] / 2.0];
                ui.icon_button(key, r, glyph, Flags::default());
                let hint = if key == id("settings") { "打开设置" } else { "撤销" };
                ui.hover_tag(key, r, [x + ib[0] / 2.0, row[3] + gap + ui.size("toolbar_tag")[1]], hint, "toolbar_tag", measure);
            }
            for (key, text, w) in actions {
                let flags = Flags { selected: key == id("view").child(self.serial), ..Default::default() };
                ui.button_as(key, [x, y - bh / 2.0, x + w, y + bh / 2.0], None, text, "notice_action", flags);
                x += w;
            }
            row
        });
    }
}

impl Shown {
    fn hold(&self, theme: &Theme) -> Duration {
        Duration::from_secs_f64(theme.transition(if self.tail.is_none() { "receipt_hold" } else { "notice_hold" }).secs())
    }
}
