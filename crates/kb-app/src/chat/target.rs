//! 目标白板（星芒片，design/ai-demo.md「目标白板」）：AI 往哪块白板写只有这一处。输入框上方那一排最前面。
//! 没钉住 = 跟着用户眼前那块（`ChatPane::target`，同 nav.rs `board_here` 报给命令层的那块）：片上写那块的名字，不点亮。
//! 点片打开选白板的弹层（board_picker.rs，白板页上，当前目标高亮）；选了就钉住（点亮、带 ×），一直钉着跨消息，× 回到跟随。
//! 白板概要的"当前白板"和目标是同一块（kb-ai picks.rs），AI 不会拿到两块打架的白板。

use kb_ai::Target;
use kb_domain::{board, Snapshot};
use kb_ui::Event;

use crate::board_picker::Choice;

use super::view::id;

/// 星芒片上写的名字：新演示白板、主地图此刻的名字、那块白板的名字（板已经没了按主地图写，界面下一帧也会退回跟随）。
pub fn label(target: Target, snap: &Snapshot) -> String {
    match target {
        Target::NewDemo => "新演示白板".into(),
        Target::Main => board::main_name(snap).into(),
        Target::Board(b) => board::space(snap, b).map_or_else(|| board::main_name(snap).into(), |(_, name)| crate::board_picker::shown(snap, &name).into()),
    }
}

/// 这一帧星芒片上的点击：点片返回 true（白板页打开选白板的弹层），点 × 取消钉住、回到跟随。
pub fn clicked(events: &[Event], pinned: &mut Option<Target>) -> bool {
    let mut open = false;
    for e in events {
        if matches!(e, Event::Clicked(i) if *i == id("target")) {
            open = true;
        } else if matches!(e, Event::Clicked(i) if *i == id("target").part("x")) {
            *pinned = None;
        }
    }
    open
}

/// 弹层里选中的一项 → 钉住的目标（本书专属白板只在阅读页有，这里不会出现）。
pub fn pin(choice: &Choice) -> Option<Target> {
    match choice {
        Choice::NewDemo => Some(Target::NewDemo),
        Choice::Main => Some(Target::Main),
        Choice::Board { id, .. } => Some(Target::Board(*id)),
        Choice::Book => None,
    }
}

/// 目标在弹层里对应哪一项（高亮它）。
pub fn choice(target: Target, snap: &Snapshot) -> Choice {
    match target {
        Target::NewDemo => Choice::NewDemo,
        Target::Main => Choice::Main,
        Target::Board(id) => Choice::Board { id, name: label(target, snap) },
    }
}
