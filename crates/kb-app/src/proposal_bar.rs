//! 白板上提议虚线框的两个小字按钮（kb-ui 画）：框的右上角、压在边线上，"确认""拒绝"两个字，没有底色块。
//! 只摆控件、把点了什么变成（提议 key, 是否确认）；框在哪由白板给（kb-scene `proposal_frames`），确认 / 拒绝的写入发给命令线程。
//! 和建议线的按钮（edge_bar.rs）共用同一份 kb-ui 状态和"鼠标在不在按钮上"的格子表（`EdgeBar::hits`）。

use kb_domain::Id;
use kb_scene::{draw::Rect, Board};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Measure as _, Ui, font_of, id::Id as UiId};

use crate::measure::Measure;

/// 提议的 key：（消息 id，第几块）。
pub type Key = (Id, usize);

#[derive(Default)]
pub struct ProposalBar {
    measure: Measure,
    /// 上一帧摆了按钮的提议。
    shown: Vec<Key>,
}

fn id(key: Key, part: &str) -> UiId {
    UiId::new("proposal_bar").child(key.0.seed() as usize).child(key.1).part(part)
}

fn overlap(a: Rect, b: &Rect) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

impl ProposalBar {
    /// side：聊天栏占的宽；covered：这一帧已经摆好的工具条、顶栏占的格子。按钮的格子跟它们重叠就不摆（不然一下点中两处）。
    /// 摆出去的格子记进 hits（落在上面的鼠标不给白板）。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, board: &Board, d: f32, side: f32, covered: &[&[Rect]], hits: &mut Vec<Rect>) {
        self.shown.clear();
        for &(key, r) in board.proposal_frames() {
            // 从右往左排：拒绝在最右，确认在它左边。
            let mut right = r[2] - theme.frame.proposal.pad * d;
            for (part, text, style) in [("decline", "拒绝", "proposal_decline"), ("accept", "确认", "proposal_accept")] {
                let s = theme.ui_style(style, &[]);
                let (h, w) = (s.size[1] * d, self.measure.width(text, font_of(&s.title, &theme.global.font), s.title.size, s.title.weight) * d + s.padding * d * 2.0);
                let cell = [right - w, r[1] - h / 2.0, right, r[1] + h / 2.0];
                right = cell[0];
                if cell[0] < side || covered.iter().any(|rs| rs.iter().any(|c| overlap(cell, c))) {
                    continue;
                }
                ui.button_as(id(key, part), cell, None, text, style, Flags::default());
                hits.push(cell);
                if !self.shown.contains(&key) {
                    self.shown.push(key);
                }
            }
        }
    }

    /// 这一帧的控件事件 → （提议 key, true = 确认 / false = 拒绝）。
    pub fn handle(&self, events: &[Event]) -> Option<(Key, bool)> {
        events.iter().find_map(|e| match *e {
            Event::Clicked(i) => self.shown.iter().find_map(|&key| [("accept", true), ("decline", false)].into_iter().find(|&(part, _)| i == id(key, part)).map(|(_, accept)| (key, accept))),
            _ => None,
        })
    }
}
