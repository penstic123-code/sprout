//! 画白板这边的 AI 演示（规则在 ai_board.rs）：正在讲的卡外一圈很淡的紫光（`[ai_demo] ring`、`ring_width`，不加光点）、
//! 卡角小号（第几步）、板上一排图标钮（指着出名字）：演示板上 = 保留 · 拿掉；
//! 被 AI 这一轮改过的板上（`ChatPane::changed` 的 boards 里有当前地图，或 boards 空 = 只有收集盒草稿）=「AI 改了 N 张」+ 保留 · 撤回；
//! 这一轮还在讲、用户停了跟随时，哪块板上都在末尾加一颗跟随。只画和认点了哪颗，做什么在 board_page.rs。

use kb_domain::{demo, Id, Snapshot};
use kb_scene::{
    draw::{Align, Prim, Rect},
    board::Board,
};
use kb_theme::Theme;
use kb_ui::{Event, Icon, Ui};

use crate::{ai_board::{self, AiBoard}, chat::ChatPane, measure::Measure, paint};

/// 板上的钮点了哪颗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// 演示板（枢纽卡）放进主白板 / 拿掉。
    Keep(Id),
    Remove(Id),
    Follow,
    /// 「AI 改了 N 张」：留着（收起这条）/ 整轮撤回。
    Accept,
    Revert,
}

/// 一颗钮：动作、图标、指着出的名字。
const KEEP: (&str, Icon, &str) = ("keep", Icon::Check, "保留");
const REMOVE: (&str, Icon, &str) = ("remove", Icon::Undo, "拿掉");
const FOLLOW: (&str, Icon, &str) = ("follow", Icon::Spark, "跟随");
const REVERT: (&str, Icon, &str) = ("revert", Icon::Undo, "撤回");

fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("ai_board").part(name)
}

/// 这一帧板上那排：前面写的字和几颗钮。
pub type Row = (Option<String>, Vec<(&'static str, Icon, &'static str)>);

/// 这一帧板上出哪几颗钮、前面写什么字。here 是当前空间（框实例，None = 根空间），演示板就是它的枢纽卡。
pub fn row(ai: &AiBoard, chat: &ChatPane, snap: &Snapshot, here: Option<Id>) -> Row {
    let board = here.and_then(|f| snap.instance(f)).map(|i| i.node).filter(|n| snap.nodes.get(n).is_some_and(demo::is_demo));
    let follow = ai.paused().then_some(FOLLOW);
    match (board, chat.changed.as_ref().filter(|c| c.boards.is_empty() || c.boards.contains(&here))) {
        (Some(_), _) => (None, [KEEP, REMOVE].into_iter().chain(follow).collect()),
        (None, Some(c)) => (Some(format!("AI 改了 {} 张", c.n)), [KEEP, REVERT].into_iter().chain(follow).collect()),
        (None, None) => (None, follow.into_iter().collect()),
    }
}

/// 指点和卡角小号（演示板里，按这一帧画出来的卡）：讲到第几步的卡角上写步数；这一轮还在讲时，最后一步的卡外一圈淡紫光。
pub fn marks(chat: &ChatPane, ai: &AiBoard, snap: &Snapshot, board: &Board, here: Option<Id>, theme: &Theme, d: f32) -> Vec<Prim> {
    let mut out = Vec::new();
    let Some(frame) = here.and_then(|f| snap.instance(f)).filter(|i| snap.nodes.get(&i.node).is_some_and(demo::is_demo)) else { return out };
    let at = |card: Id| snap.instances.iter().find(|i| i.node == card && i.parent == Some(frame.id)).and_then(|i| board.index().rect(i.id));
    let look = &theme.ai_demo;
    if ai.showing() == Some(frame.id)
        && let Some((_, steps)) = ai_board::this_turn(chat)
        && let Some(crate::chat::DemoStep { cards, .. }) = steps.last()
    {
        let w = look.ring_width * d;
        // 边框只有 Pen::border 一个入口：一圈实线，贴在纸边外面半个线宽。
        let pen = kb_scene::pencil::Pen { pencil: &theme.pencil, color: look.ring.0, width: w, dpr: d, seed: 0 };
        for r in cards.iter().filter_map(|&c| at(c)) {
            pen.border(&mut out, [r[0] - w / 2.0, r[1] - w / 2.0, r[2] + w / 2.0, r[3] + w / 2.0], w, d, false, [0.0, 0.0]);
        }
    }
    let style = &theme.ui_style("board_count", &[]).title;
    for (k, cards) in ai_board::steps_of(chat, frame.node).into_iter().enumerate() {
        for r in cards.iter().filter_map(|&c| at(c)) {
            let pad = look.ring_width * d;
            paint::text(&mut out, theme, [r[0] + pad, r[1] + pad], r[2] - r[0], &(k + 1).to_string(), style, d, Align::Start);
        }
    }
    out
}

/// 板上那排钮（白板露出来那块的顶上居中）。
pub fn buttons(ui: &mut Ui, (label, keys): Row, theme: &Theme, area: [f32; 4], d: f32, m: &mut Measure) {
    if keys.is_empty() {
        return;
    }
    let b = theme.ui_style("icon_button", &[]);
    let (side, gap) = (b.size[0] * d, b.padding * d);
    // 字宽向上取整再多一点（同 kb-ui chips.rs）：正好等宽时排版的舍入会把最后一个字挤掉。
    let text_w = label.as_deref().map_or(0.0, |t| (paint::width(m, theme, t, &theme.ui_style("board_count", &[]).title).ceil() + 1.0) * d);
    let text = if label.is_some() { text_w + gap } else { 0.0 };
    let w = text + keys.len() as f32 * side + (keys.len() as f32 + 1.0) * gap;
    let top = area[1] + gap * 2.0;
    let left = (area[0] + area[2] - w) / 2.0;
    let bar: Rect = [left, top, left + w, top + side + gap];
    ui.surface(id("bar"), bar, "float_bar");
    if let Some(t) = &label {
        // 字只占量出来的那么宽（`label` 会按部件的 padding 往里缩，这一条没有那块空）。
        ui.label_centered([left + gap, top, left + gap + text_w, top + side + gap], t, "board_count");
    }
    for (k, (name, icon, tag)) in keys.into_iter().enumerate() {
        let x = left + gap + text + k as f32 * (side + gap);
        let r: Rect = [x, top + gap / 2.0, x + side, top + gap / 2.0 + side];
        ui.icon_button(id(name), r, icon, Default::default());
        ui.hover_tag(id(name).part("tag"), r, [(r[0] + r[2]) / 2.0, top - gap / 2.0], tag, "toolbar_tag", m);
    }
}

/// 认这一帧点了哪颗钮。
pub fn clicked(events: &[Event], snap: &Snapshot, here: Option<Id>) -> Option<Act> {
    let board = here.and_then(|f| snap.instance(f)).map(|i| i.node).filter(|n| snap.nodes.get(n).is_some_and(demo::is_demo));
    events.iter().find_map(|e| match e {
        Event::Clicked(c) if *c == id(KEEP.0) => Some(board.map_or(Act::Accept, Act::Keep)),
        Event::Clicked(c) if *c == id(REMOVE.0) => board.map(Act::Remove),
        Event::Clicked(c) if *c == id(FOLLOW.0) => Some(Act::Follow),
        Event::Clicked(c) if *c == id(REVERT.0) => Some(Act::Revert),
        _ => None,
    })
}
