//! 编辑页光标所在的块露出 Markdown 符号（design/editor.md「所见即所得的编辑」，实时预览的做法）。
//! 块头的符号（`## `、`- `、`> `）在光标进这块时露出；行内标记（`**`、`*`、`` ` ``、`[[ ]]`、`[ ](…)`）只在光标或选区碰到的那一段露出，
//! 别处照旧藏着、按样式画，所以光标进出一段时只有这一段变长变短，字不整块跳。露出的符号由调用方画淡（`faint`）。
//!
//! 草稿（markdown_write::Draft）仍是去掉符号的字 + 标记；`View` 是"草稿 + 露出的符号"那段给人看、给光标走的字，
//! 带两个方向的位置换算。改字（`edit`）时没碰到露出的符号就照普通字改草稿；碰到了（删一个 `*`、在 `[[ ]]` 里打字、改 `#` 的个数），
//! 就把那一段连同符号当 Markdown 原文重读一遍（markdown.rs，读法只有一份），读出什么就是什么。符号就是写下去的那几个（`prefix` / `delims`）。

use std::ops::Range;

use crate::{
    markdown::{Block, Kind, Mark, Run, parse},
    markdown_write::{Draft, delims},
};

/// 露出来的一处：块头，或一段行内标记连同两头的符号。
#[derive(Clone, Debug)]
struct Shown {
    /// 在显示的字里整段（开头符号 + 字 + 结尾符号）的范围。
    view: Range<usize>,
    /// 这段字在草稿里的范围（块头是 0..0）。
    draft: Range<usize>,
    open: usize,
    close: usize,
    head: bool,
}

/// 光标那块此刻显示的字。
#[derive(Clone, Debug)]
pub struct View {
    pub text: String,
    /// 按位置排好；块头在最前。
    shown: Vec<Shown>,
}

impl View {
    /// 草稿 d、选区 sel（草稿里的字节，光标时两头相等）此刻显示成什么：块头露出，碰到 sel 的行内标记露出。
    pub fn of(d: &Draft, sel: Range<usize>) -> Self {
        let mut text = d.prefix();
        let mut shown = Vec::new();
        if !text.is_empty() {
            shown.push(Shown { view: 0..text.len(), draft: 0..0, open: text.len(), close: 0, head: true });
        }
        let mut at = 0;
        for s in d.spans.iter().filter(|s| s.range.start <= sel.end && sel.start <= s.range.end) {
            let inner = &d.text[s.range.clone()];
            let (open, close) = delims(inner, &s.mark);
            if open.is_empty() && close.is_empty() {
                continue;
            }
            text.push_str(&d.text[at..s.range.start]);
            let v0 = text.len();
            text.push_str(&open);
            text.push_str(inner);
            text.push_str(&close);
            shown.push(Shown { view: v0..text.len(), draft: s.range.clone(), open: open.len(), close: close.len(), head: false });
            at = s.range.end;
        }
        text.push_str(&d.text[at..]);
        Self { text, shown }
    }

    /// 显示里的位置 → 草稿里的位置；落在符号里的归到那段字的头或尾。
    pub fn to_draft(&self, p: usize) -> usize {
        let mut shift = 0;
        for s in &self.shown {
            if p <= s.view.start {
                break;
            }
            let inner = s.view.start + s.open;
            if p < inner {
                return s.draft.start;
            }
            if p <= s.view.end - s.close {
                return s.draft.start + (p - inner);
            }
            if p < s.view.end {
                return s.draft.end;
            }
            shift += s.open + s.close;
        }
        p - shift
    }

    /// 草稿里的位置 → 显示里的位置。正好在一段的头或尾时放在符号外面（光标从外面走进来时不跳），块头的符号之后。
    pub fn to_view(&self, d: usize) -> usize {
        let mut shift = 0;
        for s in &self.shown {
            if !s.head {
                if d <= s.draft.start {
                    break;
                }
                if d < s.draft.end {
                    return s.view.start + s.open + (d - s.draft.start);
                }
            }
            shift += s.open + s.close;
        }
        d + shift
    }

    /// 露出来的符号在显示的字里的范围（画淡）。
    pub fn faint(&self) -> Vec<Range<usize>> {
        self.shown.iter().flat_map(|s| [s.view.start..s.view.start + s.open, s.view.end - s.close..s.view.end]).filter(|r| !r.is_empty()).collect()
    }

    /// 画这块用的块：草稿的行内片段，露出的符号作普通字插在两头（字和 `text` 一样，排出来和光标走的是同一份）。
    pub fn block(&self, d: &Draft) -> Block {
        let mut b = d.block();
        let mut runs = Vec::with_capacity(b.runs.len() + 2 * self.shown.len());
        let plain = |t: &str| Run { text: t.to_string(), mark: Mark::Plain };
        let mut at = 0;
        let mut shown = self.shown.iter().peekable();
        if let Some(h) = shown.next_if(|s| s.head) {
            runs.push(plain(&self.text[h.view.clone()]));
        }
        for r in b.runs.drain(..) {
            let range = at..at + r.text.len();
            at = range.end;
            match shown.next_if(|s| s.draft == range) {
                Some(s) => {
                    runs.push(plain(&self.text[s.view.start..s.view.start + s.open]));
                    runs.push(r);
                    runs.push(plain(&self.text[s.view.end - s.close..s.view.end]));
                }
                None => runs.push(r),
            }
        }
        b.runs = runs;
        b
    }

    /// 显示里的 r 换成 s，改进草稿 d；返回改完光标该在草稿的哪儿。
    pub fn edit(&self, d: &mut Draft, r: Range<usize>, s: &str) -> usize {
        // 碰到的露出处：改的范围和它相交，或光标插在它中间（插在两头外侧不算，那是普通字）。
        // 块头前面没有"外侧"：插在最前面也是改块头。
        let touched = |x: &&Shown| match x.head {
            true => r.start < x.view.end,
            false => r.start < x.view.end && r.end > x.view.start && !(r.is_empty() && (r.start == x.view.start || r.start == x.view.end)),
        };
        let hits: Vec<&Shown> = self.shown.iter().filter(touched).collect();
        if hits.is_empty() {
            let a = self.to_draft(r.start);
            d.replace_plain(a..self.to_draft(r.end), s);
            return a + s.len();
        }
        if hits[0].head {
            return self.edit_head(d, hits[0], r, s);
        }
        // 行内：碰到的几段连同改的范围当原文重读，换掉草稿里那一截。
        let u = hits.iter().map(|x| x.view.start).chain([r.start]).min().unwrap_or(r.start)..hits.iter().map(|x| x.view.end).chain([r.end]).max().unwrap_or(r.end);
        let raw = format!("{}{s}{}", &self.text[u.start..r.start], &self.text[r.end..u.end]);
        let piece = reread(&raw);
        let span = self.to_draft(u.start)..self.to_draft(u.end);
        d.replace_plain(span.clone(), &piece.text);
        for p in &piece.spans {
            d.paint(p.range.start + span.start..p.range.end + span.start, Some(p.mark.clone()));
        }
        let open = if u.start == hits[0].view.start { hits[0].open } else { 0 };
        span.start + (r.start + s.len() - u.start).saturating_sub(open).min(piece.text.len())
    }

    /// 改到块头的符号：改完的块头后面接一个字重读，读出是一种块（标题级数、列表、引文、待办）就换成它，
    /// 读不出（比如删掉了 `#` 后面的空格）就成段落、块头剩下的符号成了普通字。
    fn edit_head(&self, d: &mut Draft, h: &Shown, r: Range<usize>, s: &str) -> usize {
        let end = r.end.max(h.view.end);
        let head = format!("{}{s}{}", &self.text[..r.start], &self.text[r.end.min(h.view.end)..h.view.end]);
        let probe = format!("{head}x");
        let rest = self.to_draft(end);
        let blocks = parse(&probe);
        let read = blocks.first().filter(|b| blocks.len() == 1 && b.runs.iter().map(|r| r.text.as_str()).collect::<String>() == "x");
        match read {
            Some(b) => {
                let p = Draft::read(b, &probe);
                d.kind = match (&d.kind, &p.kind) {
                    // 嵌套的列表项改符号时层级不变（重读的只有这一行，读不出层级）。
                    (Kind::Item { depth, .. }, Kind::Item { number, task, .. }) => Kind::Item { depth: *depth, number: *number, task: *task },
                    _ => p.kind,
                };
                d.marker = p.marker;
                d.replace_plain(0..rest, "");
                0
            }
            None => {
                d.kind = Kind::Para;
                d.replace_plain(0..rest, &head);
                head.len().min(r.start + s.len())
            }
        }
    }
}

/// 一段原文重读成去掉符号的字 + 标记；首尾的空白照留（段落会把它们吃掉）。
fn reread(raw: &str) -> Draft {
    let core = raw.trim();
    let lead = &raw[..raw.len() - raw.trim_start().len()];
    let trail = &raw[raw.trim_end().len()..];
    let mut d = parse(core).first().map_or_else(Draft::para, |b| Draft::read(b, core));
    d.replace_plain(0..0, lead);
    let n = d.text.len();
    d.replace_plain(n..n, trail);
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(src: &str) -> Draft {
        Draft::read(&parse(src)[0], src)
    }

    #[test]
    fn markers_show_where_the_caret_is() {
        let d = draft("a **b** c [[猫]]");
        // 光标在 b 里：只有加粗露出。
        let v = View::of(&d, 3..3);
        assert_eq!(v.text, "a **b** c 猫");
        assert_eq!(v.to_view(2), 2);
        assert_eq!(v.to_draft(5), 3);
        // 光标在双链上：双链露出。
        let v = View::of(&d, 7..7);
        assert_eq!(v.text, "a b c [[猫]]");
        assert_eq!(v.faint(), vec![6..8, 11..13]);
        // 标题：块头露出。
        let h = draft("## 标题");
        assert_eq!(View::of(&h, 0..0).text, "## 标题");
        assert_eq!(View::of(&h, 0..0).to_view(0), 3);
    }

    #[test]
    fn editing_markers_rereads_them() {
        let mut d = draft("a **b** c");
        let v = View::of(&d, 3..3);
        // 删掉结尾的一个 `*`：成了 `**b*`，不再加粗。
        v.edit(&mut d, 6..7, "");
        assert!(d.spans.iter().all(|s| s.mark != crate::markdown_write::Inline::Strong));
        // 在加粗里打字仍是加粗。
        let mut d = draft("a **b** c");
        let v = View::of(&d, 3..3);
        let at = v.edit(&mut d, 5..5, "x");
        assert_eq!((d.text.as_str(), at), ("a bx c", 4));
        assert_eq!(d.write(), "a **bx** c");
        // 标题多打一个 `#`。
        let mut h = draft("## 标题");
        let v = View::of(&h, 0..0);
        v.edit(&mut h, 0..0, "#");
        assert_eq!(h.kind, Kind::Heading(3));
        // 删掉 `#` 后的空格：成了段落 `##标题`。
        let mut h = draft("## 标题");
        let v = View::of(&h, 0..0);
        v.edit(&mut h, 2..3, "");
        assert_eq!((h.kind.clone(), h.text.as_str()), (Kind::Para, "##标题"));
    }
}
