//! 白板上提议虚线框的两个小字按钮（kb-ui 画）：框的右上角、压在边线上，"确认""拒绝"两个字，没有底色块。
//! 只摆控件、把点了什么变成意图；框在哪由白板给（kb-scene `proposal_frames`），确认 / 拒绝的写入在 chat 的 `resolve`。

use kb_scene::{draw::Rect, Board};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Measure as _, Ui, UiState, font_of, id::Id as UiId};

use crate::measure::Measure;

pub enum Intent {
    /// 条目序号（`ChatPane::proposed` 的 id）。
    Accept(usize),
    Decline(usize),
}

#[derive(Default)]
pub struct ProposalBar {
    pub ui: UiState,
    measure: Measure,
    /// 上一帧按钮占的地方：落在这里的鼠标不给白板。
    hits: Vec<Rect>,
    /// 上一帧摆了按钮的条目序号。
    shown: Vec<usize>,
}

fn id(entry: usize, part: &str) -> UiId {
    UiId::new("proposal_bar").child(entry).part(part)
}

impl ProposalBar {
    pub fn over(&self, p: [f64; 2]) -> bool {
        let p = [p[0] as f32, p[1] as f32];
        self.hits.iter().any(|r| p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3])
    }

    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, board: &Board, d: f32) {
        self.hits.clear();
        self.shown.clear();
        for &(entry, r) in board.proposal_frames() {
            self.shown.push(entry);
            // 从右往左排：拒绝在最右，确认在它左边。
            let mut right = r[2] - theme.frame.proposal.pad * d;
            for (part, text) in [("decline", "拒绝"), ("accept", "确认")] {
                let s = theme.ui_style(if part == "accept" { "proposal_accept" } else { "proposal_decline" }, &[]);
                let (h, w) = (s.size[1] * d, self.measure.width(text, font_of(&s.title, &theme.global.font), s.title.size, s.title.weight) * d + s.padding * d * 2.0);
                let cell = [right - w, r[1] - h / 2.0, right, r[1] + h / 2.0];
                ui.button_as(id(entry, part), cell, None, text, if part == "accept" { "proposal_accept" } else { "proposal_decline" }, Flags::default());
                self.hits.push(cell);
                right = cell[0];
            }
        }
    }

    /// 这一帧的控件事件 → 意图。
    pub fn handle(&self, events: &[Event]) -> Option<Intent> {
        events.iter().find_map(|e| match *e {
            Event::Clicked(i) => self.shown.iter().find_map(|&entry| {
                if i == id(entry, "accept") {
                    Some(Intent::Accept(entry))
                } else if i == id(entry, "decline") {
                    Some(Intent::Decline(entry))
                } else {
                    None
                }
            }),
            _ => None,
        })
    }
}
