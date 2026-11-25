//! 待确认的新主题在白板上的样子：成员外面一圈淡虚线（主题 [frame.proposal]）。
//! 成员由调用方按"这一帧画在哪"给出矩形（收在收起的框里就是那个框的矩形）；这里只合并、画线、回报框的位置。
//! 按钮不在这里：kb-app 用 kb-ui 画在回报的框上。

use kb_domain::Id;
use kb_theme::Theme;

use crate::{
    draw::{Prim, Rect},
    path,
    pencil::Pen,
    ui::Proposed,
};

/// 画出每条提议的框，把（提议的 key, 框的屏幕矩形）放进 `frames`（先清空，复用调用方的 Vec）。成员一个都没画出来的不画。
/// 同一帧里矩形相同的只画第一条（整理拆出的几块圈的是同一批卡，叠在一起按钮会盖住）。
pub fn paint(out: &mut Vec<Prim>, proposals: &[Proposed], rect_of: impl Fn(Id) -> Option<Rect>, theme: &Theme, dpr: f32, frames: &mut Vec<((Id, usize), Rect)>) {
    let p = &theme.frame.proposal;
    let pad = p.pad * dpr;
    frames.clear();
    for prop in proposals {
        let Some(r) = prop.members.iter().filter_map(|&m| rect_of(m)).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]) else { continue };
        let r = [r[0] - pad, r[1] - pad, r[2] + pad, r[3] + pad];
        if frames.iter().any(|&(_, f)| f == r) {
            continue;
        }
        let pen = Pen { pencil: &theme.pencil, color: p.stroke.color.0, width: p.stroke.width * dpr, dpr, seed: prop.members[0].seed() };
        pen.line(out, &path::rect(r, p.radius * dpr), dpr, p.dash, 0, [r[0], r[1]]);
        frames.push((prop.key, r));
    }
}
