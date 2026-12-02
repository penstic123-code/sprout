//! 目标白板（星芒片，design/ai-demo.md「目标白板」）：输入框上方那一排最前面。点它打开演示白板弹窗（或跳到主白板）；
//! 要换别的白板用弹窗左上角的钮（选白板的弹层，board_picker.rs）。选了以后片点亮、写短名、带 ×，一直亮着跨消息，
//! 直到用户换或清（状态是 `ChatPane::target`）。没选时片安静地写「演示白板」= 会话自己的演示板。

use kb_ai::Target;
use kb_domain::{board, Snapshot};
use kb_scene::draw::Rect;
use kb_ui::{Event, Ui};

use super::view::id;

#[derive(Default)]
pub struct Picker {
    /// 这一帧画出来的星芒片。
    chip: Option<Rect>,
}

/// 星芒片上写什么、亮不亮：没选（或选的板已经没了）安静地写「演示白板」；选了写短名。
pub fn label(target: Target, snap: &Snapshot) -> (String, bool) {
    match target {
        Target::Session => ("演示白板".into(), false),
        Target::NewDemo => ("新演示白板".into(), true),
        Target::Main => (crate::board_picker::MAIN.into(), true),
        Target::Board(b) => board::space(snap, b).map_or(("演示白板".into(), false), |(_, name)| (crate::board_picker::shown(&name).into(), true)),
    }
}

impl Picker {
    /// 画星芒片（rect 物理像素，宽由 `kb_ui::star_chip_width` 量）。
    pub fn chip(&mut self, ui: &mut Ui, rect: Rect, target: Target, snap: &Snapshot) {
        let (text, lit) = label(target, snap);
        ui.star_chip(id("target"), rect, &text, lit);
        self.chip = Some(rect);
    }

    /// 这一帧的事件：点星芒片返回 true（由调用方打开演示白板弹窗或跳到主白板），点 × 清掉目标。
    pub fn handle(&mut self, events: &[Event], target: &mut Target) -> bool {
        let mut open_requested = false;
        for e in events {
            if matches!(e, Event::Clicked(i) if *i == id("target")) {
                open_requested = true;
            } else if matches!(e, Event::Clicked(i) if *i == id("target").part("x")) {
                *target = Target::Session;
            }
        }
        open_requested
    }
}
