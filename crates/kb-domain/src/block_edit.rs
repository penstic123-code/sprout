//! 编辑页上块结构的规则：缩进、回车切块、退格并块、表格合成、待办勾选、删块。
//! 全是 `Piece` 列表上的纯变换，不认屏幕、光标、doc；谁改了哪一块、光标放哪、写不写回由 kb-app page_edit.rs 的 Session 定。
//! 一块 = 一个 `Draft` + 它没改过时的原文（`orig`）+ 它前面原来的空白（`gap`），写回规则见 markdown_write::join。

use std::ops::Range;

use crate::{
    markdown::{Kind, is_table_sep, split_table_row},
    markdown_write::{Draft, gap},
};

/// 缩进最深几层（段落大纲和列表项共用，和 `Draft::indent` 的范围一致）。
pub const MAX_INDENT: u8 = 8;

/// 编辑里的一块。改过的块 `orig` 是 None，写回时按 draft 重新写；没改的原样写出原文。
pub struct Piece {
    pub draft: Draft,
    pub orig: Option<String>,
    pub gap: Option<String>,
}

impl Piece {
    /// 新写出来的块：没有原文，前面的空白由写回规则定。
    pub fn new(draft: Draft) -> Self {
        Self { draft, orig: None, gap: None }
    }

    fn edited(&mut self) {
        self.orig = None;
    }
}

/// k（缩进 indent）算不算 root（缩进 root_indent）的子块：段落看缩进层级，列表项看 depth，别的没有子块。
pub fn is_child(root: &Kind, root_indent: u8, k: &Kind, indent: u8) -> bool {
    match (root, k) {
        (Kind::Para, Kind::Para) => indent > root_indent,
        (Kind::Item { depth: d, .. }, Kind::Item { depth, .. }) => depth > d,
        _ => false,
    }
}

/// 第 at 块连同它的子块一起挪时，子块到哪块之前结束（不含）。
pub fn subtree_end(pieces: &[Piece], at: usize) -> usize {
    let root = &pieces[at].draft;
    let mut end = at + 1;
    while end < pieces.len() && is_child(&root.kind, root.indent, &pieces[end].draft.kind, pieces[end].draft.indent) {
        end += 1;
    }
    end
}

/// 第 at 块（段落或列表项）能不能再缩进一层 / 退回一层。前面的块要已经收进 pieces（列表项的父项、紧邻的段落）。
pub fn may_shift(pieces: &[Piece], at: usize, deeper: bool) -> bool {
    let d = &pieces[at].draft;
    let prev = at.checked_sub(1).map(|i| &pieces[i].draft);
    match d.kind {
        Kind::Para if deeper => d.indent < MAX_INDENT && !prev.is_some_and(|p| p.kind == Kind::Para && d.indent > p.indent),
        Kind::Para => d.indent > 0,
        Kind::Item { depth, .. } if deeper => depth < MAX_INDENT && prev.is_some_and(|p| matches!(p.kind, Kind::Item { depth: pd, .. } if depth <= pd)),
        Kind::Item { depth, .. } => depth > 0,
        _ => false,
    }
}

/// pieces[at..end] 一起缩进 / 退回一层。列表项的 gap 清掉，写回时按新层级重新算行首缩进。
pub fn shift(pieces: &mut [Piece], at: usize, end: usize, deeper: bool) {
    for p in &mut pieces[at..end] {
        match &mut p.draft.kind {
            Kind::Item { depth, .. } => {
                *depth = if deeper { *depth + 1 } else { *depth - 1 };
                p.gap = None;
            }
            _ => p.draft.indent = if deeper { p.draft.indent + 1 } else { p.draft.indent - 1 },
        }
        p.edited();
    }
}

/// 回车在光标处（选区 r）把第 at 块切成两块，光标进后一块开头（调用方 `at + 1`）。
/// 在块开头切（块里还有字）：上面多一个空块，原块一字不动——标题不会被降成段落，待办的勾也留在原块。
pub fn split(pieces: &mut Vec<Piece>, at: usize, r: Range<usize>) {
    let p = &mut pieces[at];
    let kind = p.draft.kind.clone();
    if !r.is_empty() {
        p.draft.replace(r.clone(), "");
        p.edited();
    }
    if r.start == 0 && !p.draft.text.is_empty() {
        let mut above = Draft::new(Kind::Para, "");
        above.indent = p.draft.indent;
        if let Kind::Item { depth, number, task } = &kind {
            above.kind = Kind::Item { depth: *depth, number: *number, task: task.map(|_| false) };
        }
        let gap = p.gap.take();
        pieces.insert(at, Piece { draft: above, orig: None, gap });
        return;
    }
    // 段落（不缩进）末尾回车：只多一个空行（空行块 n+1；下一块不是空行块就插 Gap{1}），不再留空段落。
    if r.start == p.draft.text.len() && kind == Kind::Para && p.draft.indent == 0 {
        match pieces.get_mut(at + 1) {
            Some(g) if matches!(g.draft.kind, Kind::Gap { .. }) => {
                g.draft.text.insert(0, '\n');
                g.draft.kind = Kind::Gap { lines: g.draft.text.len() + 1 };
                g.orig = None;
            }
            _ => pieces.insert(at + 1, Piece::new(Draft::new(Kind::Gap { lines: 1 }, ""))),
        }
        return;
    }
    let mut rest = p.draft.clone();
    p.draft.replace(r.start..p.draft.text.len(), "");
    rest.replace(0..r.start, "");
    p.edited();
    let keep_indent = if kind == Kind::Para { p.draft.indent } else { 0 };
    rest.kind = match kind {
        Kind::Item { depth, number, task } => Kind::Item { depth, number: number.map(|n| n + 1), task: task.map(|_| false) },
        _ => Kind::Para,
    };
    rest.indent = keep_indent;
    pieces.insert(at + 1, Piece::new(rest));
}

/// 表格末尾空行再按回车：去掉结尾的换行，下面接一个空段落（调用方 `at + 1`）。
pub fn leave_table(pieces: &mut Vec<Piece>, at: usize) {
    let p = &mut pieces[at];
    p.draft.text = p.draft.text.trim_end_matches('\n').to_string();
    p.edited();
    pieces.insert(at + 1, Piece::new(Draft::para()));
}

/// 第 at 块是刚打完的 `| --- | --- |`、上一块是 `| 列1 | 列2 |`：合成一个 Markdown 表格块并补一行空数据行，返回光标在新表格字里的位置。
/// at 变成 at - 1（调用方）。不是这种情形返回 None，什么也不动。
pub fn merge_table(pieces: &mut Vec<Piece>, at: usize) -> Option<usize> {
    let sep = &pieces[at].draft;
    if at == 0 || sep.kind != Kind::Para || !is_table_sep(&sep.text) {
        return None;
    }
    let head = &pieces[at - 1].draft;
    if head.kind != Kind::Para || !head.text.contains('|') {
        return None;
    }
    let sep = pieces.remove(at);
    let head = &mut pieces[at - 1];
    let cols = split_table_row(&head.draft.text).len().max(1);
    let empty_row = format!("|{}|", "  |".repeat(cols).trim_end_matches('|'));
    let combined = format!("{}\n{}\n{empty_row}", head.draft.text.trim(), sep.draft.text.trim());
    let caret = combined.len().saturating_sub(empty_row.len()) + 2;
    head.draft = Draft::new(Kind::Table, &combined);
    head.edited();
    Some(caret)
}

/// 块开头退格先做什么。
#[derive(Debug, PartialEq)]
pub enum Back {
    /// 有缩进：退回一层（调用方走 `shift`）。
    Outdent,
    /// 块变回段落，光标在开头。
    ToPara,
    /// 什么也不做（有字的代码块：并进上一段会丢格式）。
    Stay,
    /// 是个普通段落（或只剩一行的空行块）：该接到前一块后面（`merge_prev`）。
    Merge,
    /// 空行块少了一行，光标还在它开头。
    Shrunk,
}

/// 光标在第 at 块开头按退格。只改这一块的种类；接到前一块是 `merge_prev`。
pub fn back(pieces: &mut [Piece], at: usize) -> Back {
    let d = &mut pieces[at].draft;
    match d.kind {
        Kind::Item { depth, .. } if depth > 0 => Back::Outdent,
        Kind::Para if d.indent > 0 => Back::Outdent,
        Kind::Para => Back::Merge,
        Kind::Gap { lines } if lines > 1 => {
            d.text.pop();
            d.kind = Kind::Gap { lines: lines - 1 };
            pieces[at].edited();
            Back::Shrunk
        }
        Kind::Gap { .. } => Back::Merge,
        Kind::Code { .. } if !d.text.is_empty() => Back::Stay,
        _ => {
            d.kind = Kind::Para;
            pieces[at].edited();
            Back::ToPara
        }
    }
}

/// 第 at 块（段落）的字接到前一块后面，返回接缝在前一块字里的位置（光标放这儿，调用方 `at - 1`）。
/// 前一块是图片、分隔线这种不能打字的块不接（退格不会一键删图），返回 None。
pub fn merge_prev(pieces: &mut Vec<Piece>, at: usize) -> Option<usize> {
    if at == 0 || matches!(pieces[at - 1].draft.kind, Kind::Image { .. } | Kind::Rule) {
        return None;
    }
    let cur = pieces.remove(at);
    let prev = &mut pieces[at - 1];
    let seam = prev.draft.text.len();
    prev.draft.replace(seam..seam, &cur.draft.text);
    for s in cur.draft.spans {
        prev.draft.paint(s.range.start + seam..s.range.end + seam, Some(s.mark));
    }
    prev.edited();
    Some(seam)
}

/// 第 at 块是空行块、里面被打了字（或字接了进来）：每一段连着的非空行成一个段落，每一段连着的空行还是空行块（行数照数）。
/// 一个空行块的 n 行就是 n-1 个换行；光标在第 k 行打字，就是上面 k 行、这一行成段落、下面 n-1-k 行。
/// caret 是光标在这块字里的位置；返回光标所在的块（第几块）和它里面的位置。不是空行块什么也不动。
pub fn settle_gap(pieces: &mut Vec<Piece>, at: usize, caret: usize) -> (usize, usize) {
    if !matches!(pieces[at].draft.kind, Kind::Gap { .. }) {
        return (at, caret);
    }
    // 连着的同类行（空 / 非空）为一段：（是不是空行, 起点, 行）。
    let mut runs: Vec<(bool, usize, Vec<&str>)> = Vec::new();
    let mut from = 0;
    for line in pieces[at].draft.text.split('\n') {
        match runs.last_mut() {
            Some(r) if r.0 == line.is_empty() => r.2.push(line),
            _ => runs.push((line.is_empty(), from, vec![line])),
        }
        from += line.len() + 1;
    }
    let mut hit = (0, 0);
    let mut out: Vec<Piece> = Vec::with_capacity(runs.len());
    for (k, (empty, from, lines)) in runs.iter().enumerate() {
        let text = lines.join("\n");
        if (*from..=from + text.len()).contains(&caret) {
            hit = (k, caret - from);
        }
        let kind = if *empty { Kind::Gap { lines: lines.len() } } else { Kind::Para };
        out.push(Piece::new(Draft::new(kind, &text)));
    }
    // 整次编辑最前面的块没有"前一块"，它前面的空白要写明（join 只对没写明的第一块写空）。
    if at == 0 {
        out[0].gap = Some(gap(&Kind::Para, &out[0].draft.kind, ""));
    }
    pieces.splice(at..=at, out);
    (at + hit.0, hit.1)
}

/// 点待办方框：切换完成态。不是待办返回 false。
pub fn toggle_task(p: &mut Piece) -> bool {
    let Kind::Item { task: Some(done), .. } = &mut p.draft.kind else { return false };
    *done = !*done;
    p.edited();
    true
}

/// 删掉第 k 块：后一块前面原来的空白作废（它要接在更前面的块后面）。删空了留一个空段落。
pub fn remove(pieces: &mut Vec<Piece>, k: usize) {
    pieces.remove(k);
    if k < pieces.len() {
        pieces[k].gap = None;
    }
    if pieces.is_empty() {
        pieces.push(Piece::new(Draft::para()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(kind: Kind, text: &str) -> Piece {
        Piece { draft: Draft::new(kind, text), orig: Some(text.into()), gap: None }
    }

    /// 标题开头按回车：标题还是标题（不降成段落），上面多一个空段落。
    #[test]
    fn enter_at_heading_start_keeps_heading() {
        let mut v = vec![piece(Kind::Heading(2), "章节")];
        split(&mut v, 0, 0..0);
        assert_eq!(v.len(), 2);
        assert_eq!((&v[0].draft.kind, v[0].draft.text.as_str()), (&Kind::Para, ""));
        assert_eq!((&v[1].draft.kind, v[1].draft.text.as_str()), (&Kind::Heading(2), "章节"));
        assert!(v[1].orig.is_some(), "原块一个字没动，写回时保持原文");
    }

    /// 已勾的待办开头按回车：上面空出来的是没勾的，原来那条还是勾着。
    #[test]
    fn enter_at_task_start_leaves_tick_on_the_task() {
        let mut v = vec![piece(Kind::Item { depth: 0, number: None, task: Some(true) }, "买菜")];
        split(&mut v, 0, 0..0);
        assert!(matches!(v[0].draft.kind, Kind::Item { task: Some(false), .. }));
        assert!(matches!(v[1].draft.kind, Kind::Item { task: Some(true), .. }));
    }

    /// 代码块开头退格：有字就不动（不并进上一段丢格式）；空的变回段落。
    #[test]
    fn backspace_at_code_start_keeps_the_code() {
        let mut v = vec![piece(Kind::Para, "上一段"), piece(Kind::Code { lang: String::new() }, "let a = 1;")];
        assert_eq!(back(&mut v, 1), Back::Stay);
        assert_eq!(v.len(), 2);
        v[1].draft.text.clear();
        assert_eq!(back(&mut v, 1), Back::ToPara);
        assert_eq!(v[1].draft.kind, Kind::Para);
    }

    fn gap(n: usize) -> Piece {
        Piece::new(Draft::new(Kind::Gap { lines: n }, &"\n".repeat(n - 1)))
    }

    fn lines(v: &[Piece]) -> Vec<(Kind, String)> {
        v.iter().map(|p| (p.draft.kind.clone(), p.draft.text.clone())).collect()
    }

    /// 段末回车一次 = 一个空行（Gap{1}）；再回车在空行里加一行；下一块已是空行块就是 n+1。不留空段落。
    #[test]
    fn enter_adds_exactly_one_blank_line() {
        let mut v = vec![piece(Kind::Para, "上"), piece(Kind::Para, "下")];
        split(&mut v, 0, "上".len().."上".len());
        assert_eq!(lines(&v)[1].0, Kind::Gap { lines: 1 });
        assert_eq!(v.len(), 3);
        let mut v = vec![piece(Kind::Para, "上"), gap(2), piece(Kind::Para, "下")];
        let end = "上".len();
        split(&mut v, 0, end..end);
        assert_eq!(lines(&v)[1].0, Kind::Gap { lines: 3 });
        assert_eq!(v.len(), 3);
    }

    /// 空行块里打字：那一行成段落，上下各留原来的空行；空的不留；字接进来也一样。
    #[test]
    fn typing_in_a_gap_turns_the_line_into_a_para() {
        let mut v = vec![gap(3)];
        v[0].draft.text = "\n字\n".into();
        assert_eq!(settle_gap(&mut v, 0, "\n字".len()), (1, "字".len()));
        assert_eq!(lines(&v), [(Kind::Gap { lines: 1 }, "".into()), (Kind::Para, "字".into()), (Kind::Gap { lines: 1 }, "".into())]);
        assert_eq!(v[0].gap.as_deref(), Some(""));
        let mut v = vec![gap(1)];
        v[0].draft.text = "字".into();
        assert_eq!(settle_gap(&mut v, 0, 3), (0, 3));
        assert_eq!(lines(&v), [(Kind::Para, "字".into())]);
        assert_eq!(v[0].gap.as_deref(), Some("\n\n"));
    }

    /// 空行块开头退格：少一行；只剩一行再退，空行块并掉（落到上一块末尾）。段落开头退格接进上面的空行块：空行少一行。
    #[test]
    fn backspace_shrinks_the_gap() {
        let mut v = vec![piece(Kind::Para, "上"), gap(2), piece(Kind::Para, "下")];
        assert_eq!(back(&mut v, 1), Back::Shrunk);
        assert_eq!(lines(&v)[1], (Kind::Gap { lines: 1 }, "".into()));
        assert_eq!(back(&mut v, 1), Back::Merge);
        assert_eq!(merge_prev(&mut v, 1), Some("上".len()));
        assert_eq!(v.len(), 2);
        let mut v = vec![piece(Kind::Para, "上"), gap(2), piece(Kind::Para, "下")];
        assert_eq!(back(&mut v, 2), Back::Merge);
        let seam = merge_prev(&mut v, 2).unwrap();
        assert_eq!(settle_gap(&mut v, 1, seam), (2, 0));
        assert_eq!(lines(&v), [(Kind::Para, "上".into()), (Kind::Gap { lines: 1 }, "".into()), (Kind::Para, "下".into())]);
    }

    /// 图片后一段开头退格：不接、不删图。
    #[test]
    fn backspace_after_image_does_not_delete_it() {
        let mut v = vec![piece(Kind::Image { dest: "a.png".into() }, ""), piece(Kind::Para, "字")];
        assert_eq!(back(&mut v, 1), Back::Merge);
        assert_eq!(merge_prev(&mut v, 1), None);
        assert_eq!(v.len(), 2);
    }
}
