//! 块的排法：每种 `Kind` 一种（design/editor.md「排版块」表）。块的正文走 mod.rs `body`：加粗、斜体、双链下划线，都交 kb-text 真排。
//! 颜色都取纸的样式：墨（rule 色）画列表短线、方框、墨点；桌面色 fill2 是代码块的底；纸外缘 edge 是代码块那圈极淡的边；
//! 划线 strike 压在做完的待办上；引文左边是一条区域色竖条（`Col::bar`）。

use kb_domain::markdown::{Block, Kind, Mark, Run};
use kb_theme::{PageRule, Rgba, TextStyle};

use super::{Col, body, doc::{ParsedTable, Photo}, fill, frame, line, photo, raw, styled, text};
use crate::{draw::Rect, painter::Painter};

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

/// 从 y 起画一块（p.dry 时只量），返回高度。fold：列表项有子项时为 Some(是否已折叠)。
pub fn paint(p: &mut Painter, c: &Col, b: &Block, y: f32, photo: Option<&Photo>, parsed_table: Option<&ParsedTable>, fold: Option<bool>) -> f32 {
    let (t, r, d) = (c.t, c.r, c.d);
    let (s, spans) = styled(&b.runs);
    match &b.kind {
        Kind::Para => {
            let lead = c.x + b.indent as f32 * r.indent * d;
            if let Some(collapsed) = fold {
                fold_mark(p, c, lead, y, t.body.line(d), collapsed, false);
            }
            body(p, c, &s, &spans, &t.body, lead, y, (c.x + c.w - lead).max(d)).0
        }
        Kind::Heading(lvl) => {
            let scale = r.heading_scale[(*lvl as usize).saturating_sub(1).min(5)];
            let ts = TextStyle { size: t.heading.size * scale, ..t.heading };
            if let Some(collapsed) = fold {
                fold_mark(p, c, c.x, y, ts.line(d), collapsed, false);
            }
            body(p, c, &s, &spans, &ts, c.x, y, c.w).0
        }
        Kind::Item { depth, number, task: None } => {
            let lead = c.x + *depth as f32 * r.indent * d;
            let lh = t.body.line(d);
            if let Some(collapsed) = fold {
                fold_mark(p, c, lead, y, lh, collapsed, true);
            }
            match number {
                None if c.field.is_none() => {
                    let [bw, bh] = r.bullet.map(|v| v * d);
                    let (bx, by) = (lead + r.bullet_x * d, y + (lh - bh) / 2.0);
                    if fold == Some(true) {
                        let hd = r.fold_halo[0] * d;
                        let (cx, cy) = (bx + bw / 2.0, by + bh / 2.0);
                        fill(p, [cx - hd / 2.0, cy - hd / 2.0, cx + hd / 2.0, cy + hd / 2.0], hd / 2.0, Rgba(c.paper.rule.color.alpha(r.fold_halo[1])));
                    }
                    fill(p, [bx, by, bx + bw, by + bh], bw.min(bh) / 2.0, c.paper.rule.color);
                }
                Some(n) if c.field.is_none() => {
                    let ts = TextStyle { color: c.paper.rule.color, ..t.body };
                    text(p, &format!("{n}."), &ts, lead, y, r.indent * d);
                }
                _ => {}
            }
            let x = if c.field.is_some() { lead } else { lead + r.indent * d };
            body(p, c, &s, &spans, &t.body, x, y, c.x + c.w - x).0
        }
        Kind::Item { depth, task: Some(done), .. } => todo(p, c, &s, &spans, *depth, *done, y, fold),
        Kind::Quote => quote(p, c, b, y),
        Kind::Code { .. } => code(p, c, &s, y),
        Kind::Table => table(p, c, &s, parsed_table, y),
        Kind::Image { .. } => photo.map_or(0.0, |ph| photo::paint(p, c, ph, &b.plain(), y)),
        // 空行块：n 行正文行高的空白。画成 n-1 个换行的空字、和编辑时的草稿同一条路（光标就在这些行里），
        // 编辑中的盖层和写回后的正文高度一样，页不会跳。
        Kind::Gap { lines } => body(p, c, &"\n".repeat(lines - 1), &[], &t.body, c.x, y, c.w).0,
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

/// 可折叠项左侧的折角（折叠 ▸ 常驻实墨，展开 ▾ 仅在鼠标移到该行上时淡墨显示），并把热区记进 c.fold（含点位时点圆点也能折叠）。
fn fold_mark(p: &mut Painter, c: &Col, lead: f32, y: f32, lh: f32, collapsed: bool, include_bullet: bool) {
    let (r, d) = (c.r, c.d);
    let [fs, fw, fg] = r.fold.map(|v| v * d);
    let left = lead - fg - fs - fg * 0.5;
    let right = if include_bullet { lead + r.indent * d } else { lead };
    c.fold.set(Some([left, y, right, y + lh]));
    let hovered = c.pointer.is_some_and(|pt| pt[0] >= left && pt[0] <= c.x + c.w && pt[1] >= y && pt[1] <= y + lh);
    if !collapsed && !hovered {
        return;
    }
    let cx = lead - fg - fs * 0.5;
    let cy = y + lh / 2.0;
    let half = fs / 2.0;
    let q = half / 2.0;
    let (pts, color) = if collapsed {
        (vec![[cx - q, cy - half], [cx + q, cy], [cx - q, cy + half]], c.paper.rule.color)
    } else {
        (vec![[cx - half, cy - q], [cx, cy + q], [cx + half, cy - q]], Rgba(c.paper.rule.color.alpha(r.fold_dim)))
    };
    line(p, pts, color, fw);
}

/// 待办：小方框（做完的涂实、里面一个纸色的勾），字淡下去、每行压一道划线。行高 todo_line。
#[allow(clippy::too_many_arguments)]
fn todo(p: &mut Painter, c: &Col, s: &str, spans: &[crate::draw::Span], depth: u8, done: bool, y: f32, fold: Option<bool>) -> f32 {
    let (r, d) = (c.r, c.d);
    let base = if done { &c.t.done } else { &c.t.body };
    let ts = TextStyle { line_height: r.todo_line, ..*base };
    let lh = ts.line(d);
    let (bx, size) = (c.x + depth as f32 * r.indent * d, r.check_box * d);
    if let Some(collapsed) = fold {
        fold_mark(p, c, bx, y, lh, collapsed, false);
    }
    let by = y + (lh - size) / 2.0;
    let ink = c.paper.rule.color;
    if c.field.is_none() {
        c.check.set(Some([bx, y, bx + size + r.todo_gap * d * 0.5, y + lh]));
        if done {
            fill(p, [bx, by, bx + size, by + size], 0.0, ink);
            // 勾是主题里那枚线描图标 [doodle.check]，纸色。
            p.doodle("check", [bx, by], size, c.paper.fill, c.paper.fill, None, r.check_width * d);
        } else {
            let half = r.box_width * d / 2.0;
            frame(p, [bx + half, by + half, bx + size - half, by + size - half], ink, r.box_width * d);
        }
    }
    let x = if c.field.is_some() { bx } else { bx + size + r.todo_gap * d };
    let w = c.x + c.w - x;
    let (h, rows) = body(p, c, s, spans, &ts, x, y, w);
    if done && c.field.is_none() {
        // 划线压在每一行字的中间：行就是 kb-text 排出来、画出来的那几行。
        let st = c.paper.strike;
        for r in rows.iter() {
            let mid = y + (r[0] + r[1]) / 2.0 * p.k;
            line(p, vec![[x, mid], [x + (r[2] * p.k).min(w), mid]], st.color, st.width * d);
        }
    }
    h
}

/// 引文：左边一条竖条（区域色，没有就是墨）和引文等高，引文从 quote_indent 起；`— ` 开头的行是出处，小字排在下面（同卡片的认法）。
/// 有光标时整段（连出处那行）当一段字改。
fn quote(p: &mut Painter, c: &Col, b: &Block, y: f32) -> f32 {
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
    let x = c.x + r.quote_indent * d;
    let w = c.w - r.quote_indent * d;
    let mut h = body(p, c, &said, &spans, &t.quote, x, y, w).0;
    if let Some(by) = by {
        h += r.by_gap * d + text(p, &by, &t.small, x, y + h + r.by_gap * d, w);
    }
    fill(p, [c.x, y, c.x + r.quote_bar * d, y + h], r.quote_bar * d / 2.0, c.bar);
    h
}

/// 代码块：桌面色的一块（纸上挖个洞看见桌面），一圈纸外缘那么淡的边，等宽字。
fn code(p: &mut Painter, c: &Col, s: &str, y: f32) -> f32 {
    let (r, d) = (c.r, c.d);
    let [px, py] = r.code_pad.map(|v| v * d);
    let dry = std::mem::replace(&mut p.dry, true);
    let th = body(p, c, s, &[], &c.t.code, c.x + px, y + py, c.w - px * 2.0).0;
    p.dry = dry;
    let rect: Rect = [c.x, y, c.x + c.w, y + th + py * 2.0];
    fill(p, rect, 0.0, c.paper.fill2);
    frame(p, rect, c.paper.edge.color, c.paper.edge.width * d);
    body(p, c, s, &[], &c.t.code, c.x + px, y + py, c.w - px * 2.0);
    th + py * 2.0
}

/// Markdown 表格：编辑中按等宽源码画（和代码块一致，支持自由改格增行）；非编辑时渲染成带表头底色和细网格线的表格。
/// 优先使用 Doc::build 预解析的 `parsed`；`p.dry`（只测高度、滚出视口外）时只量行高不构建绘制图元。
fn table(p: &mut Painter, c: &Col, s: &str, parsed: Option<&ParsedTable>, y: f32) -> f32 {
    if c.field.is_some() {
        return code(p, c, s, y);
    }
    let fallback;
    let (headers, rows): (&[Vec<Run>], &[Vec<Vec<Run>>]) = match parsed {
        Some(t) => (&t.headers, &t.rows),
        None => {
            let Some(v) = kb_domain::markdown::table_cells(s) else {
                return code(p, c, s, y);
            };
            fallback = v;
            (&fallback.0, &fallback.1)
        }
    };
    let (r, d) = (c.r, c.d);
    let cols = headers.len().max(1);
    let [px, py] = r.table_pad.map(|v| v * d);
    let col_w = c.w / cols as f32;
    let cell_w = (col_w - px * 2.0).max(d);
    let head_ts = TextStyle { weight: c.t.heading.weight, ..c.t.body };
    let body_ts = c.t.body;
    let all_rows: Vec<(bool, &[Vec<Run>])> = std::iter::once((true, headers)).chain(rows.iter().map(|row| (false, row.as_slice()))).collect();

    // 每格只调一次 styled() 并量出行高；p.dry 时跳过图元构建。
    let mut heights = Vec::with_capacity(all_rows.len());
    let mut shaped = if p.dry { Vec::new() } else { Vec::with_capacity(all_rows.len()) };
    for &(is_head, cells) in &all_rows {
        let ts = if is_head { &head_ts } else { &body_ts };
        let mut h = ts.line(d);
        let mut row_cells = if p.dry { Vec::new() } else { Vec::with_capacity(cols) };
        for cell in cells.iter().take(cols) {
            let (cs, csp) = styled(cell);
            if !cs.is_empty() {
                let t = raw(p, &cs, &csp, ts, c.x, y, cell_w);
                let ch = c.wrap.borrow_mut().wrap(&t).0 * p.k;
                h = h.max(ch);
            }
            if !p.dry {
                row_cells.push((cs, csp));
            }
        }
        heights.push(h + py * 2.0);
        if !p.dry {
            shaped.push(row_cells);
        }
    }
    let total_h: f32 = heights.iter().sum();
    if p.dry {
        return total_h;
    }
    let head_h = heights.first().copied().unwrap_or(0.0);
    if head_h > 0.0 {
        fill(p, [c.x, y, c.x + c.w, y + head_h], 0.0, c.paper.fill2);
    }
    let code_bg = c.paper.fill2.alpha8(p.opacity);
    let strike_fg = c.t.done.color.alpha8(p.opacity);
    let mut ry = y;
    for (((is_head, _), row_cells), rh) in all_rows.iter().zip(&shaped).zip(&heights) {
        let ts = if *is_head { &head_ts } else { &body_ts };
        for (ci, (cs, csp)) in row_cells.iter().enumerate() {
            if cs.is_empty() {
                continue;
            }
            let cx = c.x + ci as f32 * col_w + px;
            let mut t = raw(p, cs, csp, ts, cx, ry + py, cell_w);
            for sp in &mut t.spans {
                if sp.mono && !sp.italic && sp.bg.is_none() {
                    sp.bg = Some(code_bg);
                }
                if sp.strike && sp.color.is_none() {
                    sp.color = Some(strike_fg);
                }
            }
            p.out.push(crate::draw::Prim::Text(t));
        }
        if ry > y {
            line(p, vec![[c.x, ry], [c.x + c.w, ry]], c.paper.edge.color, c.paper.edge.width * d);
        }
        ry += rh;
    }
    for ci in 1..cols {
        let vx = c.x + ci as f32 * col_w;
        line(p, vec![[vx, y], [vx, y + total_h]], c.paper.edge.color, c.paper.edge.width * d);
    }
    frame(p, [c.x, y, c.x + c.w, y + total_h], c.paper.edge.color, c.paper.edge.width * d);
    let [cpx, cpy] = r.code_pad.map(|v| v * d);
    c.slot.set(Some(raw(p, s, &[], &c.t.code, c.x + cpx, y + cpy, c.w - cpx * 2.0)));
    total_h
}
