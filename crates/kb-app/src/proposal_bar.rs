//! 白板上提议虚线框的两个小字按钮（kb-ui 画）：框的右上角、压在边线上，"确认""拒绝"两个字，没有底色块。
//! 只摆控件、把点了什么变成（提议 key, 是否确认）；框在哪由白板给（kb-scene `proposal_frames`），确认 / 拒绝的写入发给命令线程。
//! 和建议线的按钮（edge_bar.rs）摆在同一层（`layers::LINES`）；被更高的层（工具条、面包屑、聊天栏……）压着的按钮不摆。

use kb_domain::Id;
use kb_scene::Board;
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

impl ProposalBar {
    /// 摆出去的格子登记进命中表（落在上面的鼠标不给白板）。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, board: &Board, d: f32) {
        self.shown.clear();
        for &(key, r) in board.proposal_frames() {
            // 从右往左排：拒绝在最右，确认在它左边。
            let mut right = r[2] - theme.frame.proposal.pad * d;
            for (part, text, style) in [("decline", "拒绝", "proposal_decline"), ("accept", "确认", "proposal_accept")] {
                let s = theme.ui_style(style, &[]);
                let (h, w) = (s.size[1] * d, self.measure.width(text, font_of(&s.title, &theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d + s.padding * d * 2.0);
                let cell = [right - w, r[1] - h / 2.0, right, r[1] + h / 2.0];
                right = cell[0];
                if ui.covered(cell) {
                    continue;
                }
                ui.button_as(id(key, part), cell, None, text, style, Flags::default());
                ui.claim(cell);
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
