//! 编辑页的一块 → Markdown（design/editor.md「所见即所得的编辑」）。markdown.rs 只读；往回写只有这里。
//! 编辑中的一块是 `Draft`：块的种类、去掉符号的纯文字、几段行内标记（不重叠）。从读出来的 `Block` 得到它，
//! 改字、加粗、行首快捷写法都改它，写回时 `write` 出这几块的 Markdown，调用方只换掉原文里这几块的字节范围，别处一个字不动。
//! 同一段字上只有一种标记（和读法一样：加粗里的斜体读出来就只剩加粗）。

use std::ops::Range;

use crate::markdown::{Block, Kind, Mark, Run};

/// 行内标记。双链带完整的目标（含 `#小节`），写回时原样写出。
#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Strong,
    Emph,
    Code,
    Math { display: bool },
    Wiki(String),
    Link(String),
}

impl Inline {
    /// 紧挨着它的结尾打字算不算它里面的（加粗、斜体、代码接着写；双链、链接不往外长）。
    fn sticky(&self) -> bool {
        matches!(self, Inline::Strong | Inline::Emph | Inline::Code)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub mark: Inline,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub kind: Kind,
    pub text: String,
    /// 按位置排好、不重叠、不空。
    pub spans: Vec<Span>,
}

impl Draft {
    pub fn para() -> Self {
        Self { kind: Kind::Para, text: String::new(), spans: Vec::new() }
    }

    /// 读出来的一块（src 是它所在的原文，取双链的完整目标）。
    pub fn read(b: &Block, src: &str) -> Self {
        let (mut text, mut spans) = (String::new(), Vec::<Span>::new());
        for r in &b.runs {
            let at = text.len();
            text.push_str(&r.text);
            let mark = match &r.mark {
                Mark::Plain => continue,
                Mark::Emph => Inline::Emph,
                Mark::Strong => Inline::Strong,
                Mark::Code => Inline::Code,
                Mark::Math { display } => Inline::Math { display: *display },
                Mark::Link(u) => Inline::Link(u.clone()),
                // 范围是"标题"那一截；完整目标到 `|` 或 `]]` 为止（`[[标题#小节|别名]]`）。
                Mark::Wiki(range) => {
                    let rest = &src[range.start..];
                    Inline::Wiki(rest[..rest.find(['|', ']']).unwrap_or(rest.len())].to_string())
                }
            };
            match spans.last_mut() {
                // 双链里夹着行内代码时读法会切成几段：同一个目标接起来。
                Some(s) if s.mark == mark && s.range.end == at => s.range.end = text.len(),
                _ => spans.push(Span { range: at..text.len(), mark }),
            }
        }
        spans.retain(|s| !s.range.is_empty());
        Self { kind: b.kind.clone(), text, spans }
    }

    /// 画的时候用的块（行内片段；原文范围不用，写 0..0）。
    pub fn block(&self) -> Block {
        let runs = self
            .pieces()
            .map(|(r, m)| Run {
                text: self.text[r].to_string(),
                mark: match m {
                    None => Mark::Plain,
                    Some(Inline::Strong) => Mark::Strong,
                    Some(Inline::Emph) => Mark::Emph,
                    Some(Inline::Code) => Mark::Code,
                    Some(Inline::Math { display }) => Mark::Math { display: *display },
                    Some(Inline::Wiki(_)) => Mark::Wiki(0..0),
                    Some(Inline::Link(u)) => Mark::Link(u.clone()),
                },
            })
            .collect();
        Block { kind: self.kind.clone(), runs, src: 0..0 }
    }

    /// 把 r 换成 s（打字、删字、粘贴、输入法提交都是它）。标记跟着挪；紧挨着加粗结尾打的字算加粗。
    pub fn replace(&mut self, r: Range<usize>, s: &str) {
        let n = s.len();
        let removed = r.end - r.start;
        // 挪到插进来的字前面 / 后面。
        let before = |p: usize| if p <= r.start { p } else if p >= r.end { p - removed + n } else { r.start };
        let after = |p: usize| if p < r.start { p } else if p <= r.end { r.start + n } else { p - removed + n };
        self.text.replace_range(r.clone(), s);
        for sp in &mut self.spans {
            let end = if sp.mark.sticky() && sp.range.start < r.start { after(sp.range.end) } else { before(sp.range.end) };
            sp.range = after(sp.range.start)..end;
        }
        self.spans.retain(|s| s.range.start < s.range.end);
    }

    /// Ctrl+B / Ctrl+I：r 整段已经是这种标记就去掉，否则整段换成它（原来别的标记在这段里的部分让开）。
    pub fn toggle(&mut self, r: Range<usize>, mark: Inline) {
        if r.is_empty() {
            return;
        }
        let covered = self.spans.iter().filter(|s| s.mark == mark).map(|s| s.range.end.min(r.end).saturating_sub(s.range.start.max(r.start))).sum::<usize>();
        self.paint(r.clone(), (covered < r.len()).then_some(mark));
    }

    /// r 这段换成 mark（None = 去掉标记）。
    pub fn paint(&mut self, r: Range<usize>, mark: Option<Inline>) {
        let mut out = Vec::new();
        for s in self.spans.drain(..) {
            out.push(Span { range: s.range.start..s.range.end.min(r.start), mark: s.mark.clone() });
            out.push(Span { range: s.range.start.max(r.end)..s.range.end, mark: s.mark });
        }
        out.extend(mark.map(|m| Span { range: r, mark: m }));
        out.retain(|s| s.range.start < s.range.end);
        out.sort_by_key(|s| s.range.start);
        for s in out {
            match self.spans.last_mut() {
                Some(l) if l.mark == s.mark && l.range.end == s.range.start => l.range.end = s.range.end,
                _ => self.spans.push(s),
            }
        }
    }

    /// 行首快捷写法：段落开头打了 `# `、`- `、`1. `、`> `、`[] `、```` ``` ````、`---`，当场变成对应的块，符号从字里拿掉。
    /// 返回拿掉了几个字节（调用方把光标往前挪这么多）；不是快捷写法返回 None。
    pub fn shortcut(&mut self) -> Option<usize> {
        if self.kind != Kind::Para {
            return None;
        }
        let t = self.text.as_str();
        let hashes = t.bytes().take_while(|&b| b == b'#').count();
        let digits = t.bytes().take_while(u8::is_ascii_digit).count();
        let (kind, cut) = if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
            (Kind::Heading(hashes as u8), hashes + 1)
        } else if t.starts_with("- ") || t.starts_with("* ") {
            (Kind::Item { depth: 0, number: None, task: None }, 2)
        } else if digits > 0 && t[digits..].starts_with(". ") {
            (Kind::Item { depth: 0, number: t[..digits].parse().ok(), task: None }, digits + 2)
        } else if t.starts_with("> ") {
            (Kind::Quote, 2)
        } else if t.starts_with("[] ") || t.starts_with("[ ] ") {
            (Kind::Item { depth: 0, number: None, task: Some(false) }, if t.starts_with("[ ] ") { 4 } else { 3 })
        } else if t == "```" {
            (Kind::Code { lang: String::new() }, 3)
        } else if t == "---" {
            (Kind::Rule, 3)
        } else {
            return None;
        };
        self.kind = kind;
        self.replace(0..cut, "");
        Some(cut)
    }

    /// 按标记切成段：（范围，标记），没标记的段是 None。
    fn pieces(&self) -> impl Iterator<Item = (Range<usize>, Option<&Inline>)> {
        let mut at = 0;
        let mut out = Vec::new();
        for s in &self.spans {
            if s.range.start > at {
                out.push((at..s.range.start, None));
            }
            out.push((s.range.clone(), Some(&s.mark)));
            at = s.range.end;
        }
        if at < self.text.len() || out.is_empty() {
            out.push((at..self.text.len(), None));
        }
        out.into_iter()
    }

    /// 这一块的 Markdown（不带结尾换行），放在行首、前面没有缩进时。
    pub fn write(&self) -> String {
        self.write_at("")
    }

    /// 这一块的 Markdown（不带结尾换行）。indent：这块所在行行首的缩进（嵌套列表项），多行的字续行时补上，读回来还在这一项里。
    /// 段落、标题、引文、列表项的每一行都过一遍行首规则（`lead`），读回来块的种类和字不变。
    pub fn write_at(&self, indent: &str) -> String {
        let inline = || self.pieces().map(|(r, m)| inline(&self.text[r], m)).collect::<String>();
        let lines = |sep: &str| inline().split('\n').map(lead).collect::<Vec<_>>().join(sep);
        match &self.kind {
            Kind::Para => lines("\n"),
            Kind::Heading(n) => {
                let mut t = lead(&inline().replace('\n', " "));
                // 结尾的 `#` 会被当成标题的收尾符号去掉。
                if t.ends_with('#') {
                    t.insert(t.len() - 1, '\\');
                }
                format!("{} {t}", "#".repeat(*n as usize))
            }
            Kind::Item { number, task, .. } => {
                let marker = number.map_or_else(|| "- ".to_string(), |n| format!("{n}. "));
                let pad = " ".repeat(marker.len());
                let check = match task {
                    Some(true) => "[x] ",
                    Some(false) => "[ ] ",
                    None => "",
                };
                format!("{marker}{check}{}", lines(&format!("\n{indent}{pad}")))
            }
            Kind::Quote => format!("> {}", lines("\n> ")),
            Kind::Code { lang } => {
                let fence = "`".repeat(longest_run(&self.text, '`').max(2) + 1);
                format!("{fence}{lang}\n{}\n{fence}", self.text)
            }
            Kind::Image { dest } => format!("![{}]({dest})", escape(&self.text)),
            Kind::Rule => "---".to_string(),
        }
    }
}

/// 一块和它原来的样子（编辑页写回用）：没改过的带原文 orig；gap 是它和前一块之间原来的空白（前一块还是原来那块时才有）。
pub struct Part<'a> {
    pub draft: &'a Draft,
    pub orig: Option<&'a str>,
    pub gap: Option<&'a str>,
}

/// 几块接着写：每块给出（它前面的空白，它的 Markdown）。没改过的块写原文、原来的空白照旧；新写的块前面按 `gap`，
/// 列表项的缩进按它自己的 depth（`Indents`），不照搬别的哪一行。indent：第一块所在行行首原有的缩进。
pub fn join(parts: &[Part], indent: &str) -> Vec<(String, String)> {
    let mut ind = Indents::default();
    let mut out: Vec<(String, String)> = Vec::with_capacity(parts.len());
    for (i, p) in parts.iter().enumerate() {
        let gap = match (p.gap, i) {
            (Some(g), _) => g.to_string(),
            (None, 0) => String::new(),
            (None, _) => gap(&parts[i - 1].draft.kind, &p.draft.kind, &ind.of(&p.draft.kind)),
        };
        // 这块所在行的行首缩进：空白里最后一个换行后面那截（第一块前面没有换行，就是调用方给的那段）。
        let at = match gap.rfind('\n') {
            Some(n) => gap[n + 1..].to_string(),
            None if i == 0 => indent.to_string(),
            None => String::new(),
        };
        let text = p.orig.map_or_else(|| p.draft.write_at(&at), str::to_string);
        ind.see(&p.draft.kind, &at, &text);
        out.push((gap, text));
    }
    out
}

/// 几块新写的块接着写（从行首开始）。
pub fn write(drafts: &[Draft]) -> String {
    let parts: Vec<Part> = drafts.iter().map(|draft| Part { draft, orig: None, gap: None }).collect();
    join(&parts, "").into_iter().map(|(g, t)| g + &t).collect()
}

/// 两块之间写什么：同一串列表的相邻项一个换行加 indent（下一项该有的缩进），别的空一行。
pub fn gap(prev: &Kind, next: &Kind, indent: &str) -> String {
    if matches!(prev, Kind::Item { .. }) && matches!(next, Kind::Item { .. }) { format!("\n{indent}") } else { "\n\n".to_string() }
}

/// 一串列表里各层的缩进：记下写过（或原样留着）的项所在行的缩进和它的符号宽（`- `、`12. `）。
/// 同层的新项照上一个同层项缩进；深一层的对齐上一层项的正文起点（CommonMark 认子项就看这个）；顶层不缩进。
#[derive(Default)]
struct Indents(Vec<(u8, String, usize)>);

impl Indents {
    fn see(&mut self, kind: &Kind, indent: &str, text: &str) {
        let Kind::Item { depth, .. } = kind else { return self.0.clear() };
        while self.0.last().is_some_and(|l| l.0 >= *depth) {
            self.0.pop();
        }
        self.0.push((*depth, indent.to_string(), marker(text)));
    }

    fn of(&self, kind: &Kind) -> String {
        let Kind::Item { depth, .. } = kind else { return String::new() };
        if let Some(same) = self.0.iter().rev().find(|l| l.0 == *depth) {
            return same.1.clone();
        }
        self.0.iter().rev().find(|l| l.0 < *depth).map_or_else(String::new, |up| format!("{}{}", up.1, " ".repeat(up.2)))
    }
}

/// 列表项开头的符号连同后面的空格有多宽（`- `、`* `、`12. `、`3) `）：子项要缩进到这里。
fn marker(text: &str) -> usize {
    let b = text.as_bytes();
    let sym = match b.first() {
        Some(b'-' | b'*' | b'+') => 1,
        _ => {
            let n = b.iter().take_while(|c| c.is_ascii_digit()).count();
            if n > 0 && matches!(b.get(n), Some(b'.' | b')')) { n + 1 } else { 0 }
        }
    };
    let spaces = b[sym..].iter().take_while(|&&c| c == b' ').count();
    // 符号后面空了五格以上时，正文从一格后算起（多出来的算缩进代码）。
    sym + if (1..=4).contains(&spaces) { spaces } else { 1 }
}

fn inline(s: &str, m: Option<&Inline>) -> String {
    match m {
        None => escape(s),
        Some(Inline::Strong) => format!("**{}**", escape(s)),
        Some(Inline::Emph) => format!("*{}*", escape(s)),
        Some(Inline::Code) => {
            let ticks = "`".repeat(longest_run(s, '`') + 1);
            // 内容以反引号开头或结尾时两边各空一格，CommonMark 读的时候会去掉。
            let pad = if s.starts_with('`') || s.ends_with('`') { " " } else { "" };
            format!("{ticks}{pad}{s}{pad}{ticks}")
        }
        Some(Inline::Math { display: false }) => format!("${s}$"),
        Some(Inline::Math { display: true }) => format!("$${s}$$"),
        Some(Inline::Wiki(t)) if t == s => format!("[[{t}]]"),
        Some(Inline::Wiki(t)) => format!("[[{t}|{s}]]"),
        Some(Inline::Link(u)) => format!("[{}]({u})", escape(s)),
    }
}

/// 普通字里会被读成标记的符号前面加反斜杠（`&` 也转：不然字里的 `&amp;` 读回来变成 `&`）。
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '*' | '_' | '`' | '[' | ']' | '$' | '<' | '&') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// 一行字放在行首时不被读成块的开头。前导空白解析时会被吃掉（四个空格还会变成代码块），第一个写成字符实体；
/// `#` `>` `-` `+` `=` `~` 打头、或一串数字后跟 `.` `)` 的，在那个符号前加反斜杠（`*` `_` `` ` `` `<` `[` 在 escape 里已经转了）。
fn lead(line: &str) -> String {
    let b = line.as_bytes();
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    match b.first() {
        Some(&c @ (b' ' | b'\t')) => format!("&#{c};{}", &line[1..]),
        Some(b'#' | b'>' | b'-' | b'+' | b'=' | b'~') => format!("\\{line}"),
        _ if digits > 0 && matches!(b.get(digits), Some(b'.' | b')')) => format!("{}\\{}", &line[..digits], &line[digits..]),
        _ => line.to_string(),
    }
}

fn longest_run(s: &str, c: char) -> usize {
    s.split(|x| x != c).map(str::len).max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse;

    /// 改一块只换它的字节范围：别的块的格式、空行、注释原样不动；没改的块写回去读出来不变。
    #[test]
    fn rewrite_only_the_edited_block() {
        let src = "<!-- 注释 -->\n\n# 标题\n\n第一段 **粗** 和 [[猫#a|小猫]]  \n第二行\n\n* 星号项\n  1. 子项\n\n\n> 引文\n> — 出处\n\n```rust\nfn a() {}\n```\n";
        let bs = parse(src);
        let i = bs.iter().position(|b| b.kind == Kind::Para && b.plain().starts_with("第一段")).unwrap();
        let mut d = Draft::read(&bs[i], src);
        assert_eq!(d.text, "第一段 粗 和 小猫\n第二行");
        // 在"粗"后面接着打：还是加粗；在双链后面打：不进双链。
        let at = d.text.find(" 和").unwrap();
        d.replace(at..at, "体");
        let end = d.text.find('\n').unwrap();
        d.replace(end..end, "!");
        d.toggle(0.."第一段".len(), Inline::Emph);
        let range = bs[i].src.start..bs[i].src.end;
        let tail = src[range.clone()].len() - src[range.clone()].trim_end().len();
        let out = format!("{}{}{}", &src[..range.start], d.write(), &src[range.end - tail..]);
        let expect = src.replace("第一段 **粗** 和 [[猫#a|小猫]]  \n", "*第一段* **粗体** 和 [[猫#a|小猫]]!\n");
        assert_eq!(out, expect);
        // 别的块写回来读出来一样（列表项、引文、代码块、标题）。
        for b in parse(src).iter().filter(|b| b.kind != Kind::Para) {
            let d = Draft::read(b, src);
            let again = parse(&d.write());
            assert_eq!(Draft::read(&again[0], &d.write()).text, d.text, "{:?}", b.kind);
            // 列表项单独写出来是顶层（层级在原文的缩进里，那段不归这一块）。
            if !matches!(b.kind, Kind::Item { .. }) {
                assert_eq!(again[0].kind, b.kind);
            }
        }
    }

    #[test]
    fn shortcuts_turn_into_blocks() {
        let mut d = Draft { kind: Kind::Para, text: "## 小节".into(), spans: Vec::new() };
        assert_eq!(d.shortcut(), Some(3));
        assert_eq!((d.kind.clone(), d.write()), (Kind::Heading(2), "## 小节".into()));
        let mut d = Draft { kind: Kind::Para, text: "[] 买菜".into(), spans: Vec::new() };
        d.shortcut();
        assert_eq!(d.write(), "- [ ] 买菜");
        let d = Draft { kind: Kind::Item { depth: 0, number: None, task: None }, text: "b".into(), spans: Vec::new() };
        assert_eq!(write(&[d.clone(), d]), "- b\n- b");
    }

    /// 写出再读回：块的种类（含列表层级、序号、待办）和字都不变；字里行首像块开头的符号不会变成别的块。
    #[test]
    fn write_then_read_keeps_kinds_and_text() {
        let d = |kind: Kind, text: &str| Draft { kind, text: text.into(), spans: Vec::new() };
        let item = |depth, number, task, text: &str| d(Kind::Item { depth, number, task }, text);
        let drafts = vec![
            d(Kind::Para, "开头\n---\n- x\n# x\n1. x\n> x\n```\n+ y\n=\n    四格"),
            d(Kind::Heading(2), "# 标题 #"),
            item(0, Some(1), None, "一"),
            item(1, None, None, "子\n- 不是子项"),
            item(2, Some(1), None, "孙"),
            item(1, None, Some(true), "又一个子"),
            item(0, Some(2), None, "二"),
            d(Kind::Quote, "引\n# 不是标题\n- 不是项"),
            d(Kind::Para, "a & b &amp; c\n\t制表"),
            item(0, None, None, "- 不是子项"),
        ];
        let md = write(&drafts);
        let got: Vec<(Kind, String)> = parse(&md).iter().map(|b| Draft::read(b, &md)).map(|d| (d.kind, d.text)).collect();
        let want: Vec<(Kind, String)> = drafts.into_iter().map(|d| (d.kind, d.text)).collect();
        assert_eq!(got, want, "\n{md}");
    }

    /// 写回接在原文里的列表上：新项的缩进按它自己的层级（同层照同层、深一层对齐上一层的正文），不照搬第一行。
    #[test]
    fn new_items_indent_by_their_own_depth() {
        let src = "1. 一\n   - 子";
        let bs = parse(src);
        let drafts: Vec<Draft> = bs.iter().map(|b| Draft::read(b, src)).collect();
        let next = |k: &Draft, text: &str| Draft { text: text.into(), ..k.clone() };
        let (child, top) = (next(&drafts[1], "新子"), next(&drafts[0], "新"));
        let parts = [
            Part { draft: &drafts[0], orig: Some("1. 一"), gap: None },
            Part { draft: &drafts[1], orig: Some("- 子"), gap: Some("\n   ") },
            Part { draft: &child, orig: None, gap: None },
            Part { draft: &top, orig: None, gap: None },
        ];
        let out: String = join(&parts, "").into_iter().map(|(g, t)| g + &t).collect();
        assert_eq!(out, "1. 一\n   - 子\n   - 新子\n1. 新");
        let kinds: Vec<Kind> = parse(&out).into_iter().map(|b| b.kind).collect();
        assert!(matches!(kinds[..], [Kind::Item { depth: 0, .. }, Kind::Item { depth: 1, .. }, Kind::Item { depth: 1, .. }, Kind::Item { depth: 0, .. }]), "{kinds:?}");
    }
}
