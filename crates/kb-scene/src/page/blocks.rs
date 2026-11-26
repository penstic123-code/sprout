//! 块的排法：每种 `Kind` 一种（design/editor.md「排版块」表）。块的正文走 mod.rs `body`：加粗、斜体、双链下划线，有光标时按原文真排。
//! 颜色都取纸的样式：墨（rule 色）画列表短线、方框、墨点；桌面色 fill2 是代码块的底；纸外缘 edge 是代码块那圈极淡的边；
//! 划线 strike 压在做完的待办上；红 accent 只给 `red` 的那个引号（页里哪个块拿红由 mod.rs 一处定）。

use kb_domain::markdown::{Block, Kind, Mark, Run};
use kb_theme::{PageRule, TextStyle};

use super::{Col, body, doc::Photo, fill, frame, line, line_h, photo, styled, text};
use crate::{
    draw::Rect,
    measure,
    painter::Painter,
};

/// 块前面留多少（逻辑像素）：小节标题、引文、照片、墨点前面更大；墨点后面也留它那份；同一串列表项之间不留。
pub fn gap(r: &PageRule, prev: Option<&Kind>, kind: &Kind) -> f32 {
    let Some(prev) = prev else { return 0.0 };
    let before = match kind {
        Kind::Heading(_) => r.heading_gap,
        Kind::Quote => r.quote_gap,
        Kind::Image { .. } => r.photo_gap,
        Kind::Rule => r.dots_gap,
        Kind::Item { .. } if matches!(prev, Kind::Item { .. }) => 0.0,
        _ => r.block_gap,
    };
    if *prev == Kind::Rule { before.max(r.dots_gap) } else { before }
}

/// 从 y 起画一块（p.dry 时只量），返回高度。i 是块的下标（照片微歪的种子）。
pub fn paint(p: &mut Painter, c: &Col, b: &Block, y: f32, red: bool, photo: Option<&Photo>, i: usize) -> f32 {
    let (t, r, d) = (c.t, c.r, c.d);
    let (s, spans) = styled(&b.runs);
    match &b.kind {
        Kind::Para => body(p, c, &s, &spans, &t.body, c.x, y, c.w),
        Kind::Heading(_) => body(p, c, &s, &spans, &t.heading, c.x, y, c.w),
        Kind::Item { depth, task: None, .. } => {
            let lead = c.x + *depth as f32 * r.indent * d;
            let lh = line_h(&t.body, d);
            let [bw, bh] = r.bullet.map(|v| v * d);
            fill(p, [lead + r.bullet_x * d, y + (lh - bh) / 2.0, lead + r.bullet_x * d + bw, y + (lh + bh) / 2.0], 0.0, c.paper.rule.color);
            let x = lead + r.indent * d;
            body(p, c, &s, &spans, &t.body, x, y, c.x + c.w - x)
        }
        Kind::Item { depth, task: Some(done), .. } => todo(p, c, &s, &spans, *depth, *done, y),
        Kind::Quote => quote(p, c, b, y, red),
        Kind::Code { .. } => code(p, c, &s, y),
        Kind::Image { .. } => photo.map_or(0.0, |ph| photo::paint(p, c, ph, &b.plain(), y, i)),
        Kind::Rule => {
            let (dot, step) = (r.dot * d, (r.dot + r.dot_gap) * d);
            let x0 = c.x + c.w / 2.0 - step - dot / 2.0;
            for k in 0..3 {
                let x = x0 + k as f32 * step;
                fill(p, [x, y, x + dot, y + dot], dot / 2.0, c.paper.rule.color);
            }
            dot
        }
    }
}

/// 待办：小方框（做完的涂实、里面一个纸色的勾），字淡下去、每行压一道划线。行高 todo_line。
fn todo(p: &mut Painter, c: &Col, s: &str, spans: &[crate::draw::Span], depth: u8, done: bool, y: f32) -> f32 {
    let (r, d) = (c.r, c.d);
    let base = if done { &c.t.done } else { &c.t.body };
    let ts = TextStyle { line_height: r.todo_line, ..*base };
    let lh = line_h(&ts, d);
    let (bx, size) = (c.x + depth as f32 * r.indent * d, r.check_box * d);
    let by = y + (lh - size) / 2.0;
    let ink = c.paper.rule.color;
    if done {
        fill(p, [bx, by, bx + size, by + size], 0.0, ink);
        // 勾是主题里那枚线描图标 [doodle.check]，纸色。
        p.doodle("check", [bx, by], size, c.paper.fill, c.paper.fill, None, r.check_width * d);
    } else {
        let half = r.box_width * d / 2.0;
        frame(p, [bx + half, by + half, bx + size - half, by + size - half], ink, r.box_width * d);
    }
    let x = bx + size + r.todo_gap * d;
    let w = c.x + c.w - x;
    let h = body(p, c, s, spans, &ts, x, y, w);
    // 编辑中的字是真排的，估宽折的行对不上，划线等写完再画。
    if done && c.field.is_none() {
        // 划线压在每一行字的中间：断行和 painter.text 用同一份 measure::wrap。
        let st = c.paper.strike;
        for (k, l) in measure::wrap(s, ts.size, w / d, usize::MAX).iter().enumerate() {
            let mid = y + (k as f32 + 0.5) * lh;
            line(p, vec![[x, mid], [x + (measure::width(l, ts.size) * d).min(w), mid]], st.color, st.width * d);
        }
    }
    h
}

/// 引文：左边一个大引号（red 时是纸的红 accent，否则是墨），引文从 quote_indent 起；`— ` 开头的行是出处，小字排在下面（同卡片的认法）。
/// 有光标时整段（连出处那行）当一段字改。
fn quote(p: &mut Painter, c: &Col, b: &Block, y: f32, red: bool) -> f32 {
    let (t, r, d) = (c.t, c.r, c.d);
    let mut said: Vec<Run> = Vec::new();
    let mut by = None;
    for l in b.lines() {
        let s: String = l.iter().map(|r| r.text.as_str()).collect();
        match s.strip_prefix("— ").or_else(|| s.strip_prefix("-- ")).filter(|_| c.field.is_none()) {
            Some(src) => by = Some(src.to_string()),
            None => {
                if !said.is_empty() {
                    said.push(Run { mark: Mark::Plain, text: "\n".into() });
                }
                said.extend(l);
            }
        }
    }
    let (said, spans) = styled(&said);
    let mark = TextStyle { color: if red { c.paper.accent } else { c.paper.rule.color }, ..t.mark };
    text(p, "\u{201C}", &mark, c.x, y - r.quote_lift * d, r.quote_indent * d);
    let x = c.x + r.quote_indent * d;
    let w = c.w - r.quote_indent * d;
    let mut h = body(p, c, &said, &spans, &t.quote, x, y, w);
    if let Some(by) = by {
        h += r.by_gap * d + text(p, &by, &t.small, x, y + h + r.by_gap * d, w);
    }
    h
}

/// 代码块：桌面色的一块（纸上挖个洞看见桌面），一圈纸外缘那么淡的边，等宽字。
fn code(p: &mut Painter, c: &Col, s: &str, y: f32) -> f32 {
    let (r, d) = (c.r, c.d);
    let [px, py] = r.code_pad.map(|v| v * d);
    let dry = std::mem::replace(&mut p.dry, true);
    let th = body(p, c, s, &[], &c.t.code, c.x + px, y + py, c.w - px * 2.0);
    p.dry = dry;
    let rect: Rect = [c.x, y, c.x + c.w, y + th + py * 2.0];
    fill(p, rect, 0.0, c.paper.fill2);
    frame(p, rect, c.paper.edge.color, c.paper.edge.width * d);
    body(p, c, s, &[], &c.t.code, c.x + px, y + py, c.w - px * 2.0);
    th + py * 2.0
}
