//! 编辑页的一块 → Markdown（design/editor.md「所见即所得的编辑」）。markdown.rs 只读；往回写只有这里。
//! 编辑中的一块是 `Draft`：块的种类、去掉符号的纯文字、几段行内标记（不重叠）。从读出来的 `Block` 得到它，
//! 改字、加粗、行首快捷写法都改它，写回时 `write` 出这几块的 Markdown，调用方只换掉原文里这几块的字节范围，别处一个字不动。
//! 同一段字上只有一种标记（和读法一样：又粗又斜是单独一种 `StrongEmph`）。列表项记着用户原来的符号（`*`、`+`、`1)`），HTML 原文原样写回。

use std::ops::Range;

use crate::markdown::{Block, Kind, Mark, Run};

/// 行内标记。双链带完整的目标（含 `#小节`），写回时原样写出。
#[derive(Clone, Debug, PartialEq)]
pub enum Inline {
    Strong,
    Emph,
    StrongEmph,
    Strike,
    Code,
    Math { display: bool },
    Wiki(String),
    Link(String),
    /// HTML 原文：写回不转义。
    Html,
}

impl Inline {
    /// 紧挨着它的结尾打字算不算它里面的（加粗、斜体、代码接着写；双链、链接不往外长）。
    fn sticky(&self) -> bool {
        matches!(self, Inline::Strong | Inline::Emph | Inline::StrongEmph | Inline::Strike | Inline::Code)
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
    /// 列表项的符号：无序 `-` `*` `+`，有序是序号后面那个 `.` 或 `)`。读的时候从原文取，写回照用（不统一成 `- `）；别的块用不到。
    pub marker: char,
    /// 段落大纲缩进层级（0–8，写回时在段首写等量 `\u{3000}`）。
    pub indent: u8,
}

impl Draft {
    pub fn para() -> Self {
        Self::new(Kind::Para, "")
    }

    /// 一块没有行内标记的字（列表项用 `-` / `.`）。
    pub fn new(kind: Kind, text: &str) -> Self {
        Self { kind, text: text.into(), spans: Vec::new(), marker: '-', indent: 0 }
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
                Mark::StrongEmph => Inline::StrongEmph,
                Mark::Strike => Inline::Strike,
                Mark::Code => Inline::Code,
                Mark::Html => Inline::Html,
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
        // 空行块没有字：编辑时 n 行就是 n-1 个换行，光标能停在每一行（Field 排它，和段落一个排法）。
        if let Kind::Gap { lines } = b.kind {
            text = "\n".repeat(lines - 1);
        }
        Self { kind: b.kind.clone(), text, spans, marker: marker_of(&src[b.src.clone()]), indent: b.indent }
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
                    Some(Inline::StrongEmph) => Mark::StrongEmph,
                    Some(Inline::Strike) => Mark::Strike,
                    Some(Inline::Html) => Mark::Html,
                    Some(Inline::Code) => Mark::Code,
                    Some(Inline::Math { display }) => Mark::Math { display: *display },
                    Some(Inline::Wiki(_)) => Mark::Wiki(0..0),
                    Some(Inline::Link(u)) => Mark::Link(u.clone()),
                },
            })
            .collect();
        Block { kind: self.kind.clone(), runs, src: 0..0, indent: self.indent }
    }

    /// 把 r 换成 s（打字、删字、粘贴、输入法提交都是它）。标记跟着挪；紧挨着加粗结尾打的字算加粗。
    pub fn replace(&mut self, r: Range<usize>, s: &str) {
        self.splice(r, s, true);
    }

    /// 同 `replace`，但紧挨着标记结尾打的字不算它里面的：光标那块露出符号时（markdown_reveal.rs），
    /// 光标在结尾符号外面打的字看得见是在外面，就该是普通字。
    pub fn replace_plain(&mut self, r: Range<usize>, s: &str) {
        self.splice(r, s, false);
    }

    fn splice(&mut self, r: Range<usize>, s: &str, stick: bool) {
        let n = s.len();
        let removed = r.end - r.start;
        // 挪到插进来的字前面 / 后面。
        let before = |p: usize| if p <= r.start { p } else if p >= r.end { p - removed + n } else { r.start };
        let after = |p: usize| if p < r.start { p } else if p <= r.end { r.start + n } else { p - removed + n };
        self.text.replace_range(r.clone(), s);
        for sp in &mut self.spans {
            let end = if stick && sp.mark.sticky() && sp.range.start < r.start { after(sp.range.end) } else { before(sp.range.end) };
            sp.range = after(sp.range.start)..end;
        }
        self.spans.retain(|s| s.range.start < s.range.end);
    }

    /// Ctrl+B / Ctrl+I：r 整段已经有这种标记就去掉，否则整段加上它。加粗和斜体叠成又粗又斜、去掉一样留下另一样；
    /// 别的标记（代码、链接）在这段里的部分让开。
    pub fn toggle(&mut self, r: Range<usize>, mark: Inline) {
        if r.is_empty() {
            return;
        }
        let has = |m: &Inline| *m == mark || (*m == Inline::StrongEmph && matches!(mark, Inline::Strong | Inline::Emph));
        let covered = self.spans.iter().filter(|s| has(&s.mark)).map(|s| s.range.end.min(r.end).saturating_sub(s.range.start.max(r.start))).sum::<usize>();
        let add = covered < r.len();
        // 另一样（加粗 ↔ 斜体）：叠加、拆开时用。
        let other = match mark {
            Inline::Strong => Some(Inline::Emph),
            Inline::Emph => Some(Inline::Strong),
            _ => None,
        };
        let parts: Vec<(Range<usize>, Option<Inline>)> = self
            .pieces()
            .filter_map(|(p, m)| {
                let p = p.start.max(r.start)..p.end.min(r.end);
                let next = match (add, m.cloned()) {
                    (true, Some(Inline::StrongEmph)) => Some(Inline::StrongEmph),
                    (true, Some(m)) if Some(&m) == other.as_ref() => Some(Inline::StrongEmph),
                    (true, _) => Some(mark.clone()),
                    (false, Some(Inline::StrongEmph)) => other.clone(),
                    (false, Some(m)) if m == mark => None,
                    (false, m) => m,
                };
                (!p.is_empty()).then_some((p, next))
            })
            .collect();
        for (p, m) in parts {
            self.paint(p, m);
        }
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
        } else if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
            self.marker = t.chars().next().unwrap_or('-');
            (Kind::Item { depth: 0, number: None, task: None }, 2)
        } else if digits > 0 && t[digits..].starts_with(". ") {
            self.marker = '.';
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

    /// 块头的符号（标题的 `## `、列表项的 `- ` / `1. ` 加待办的 `[ ] `、引文的 `> `）；段落、代码等没有。
    /// 写回和编辑页露出符号（markdown_reveal.rs）用这一份，露出来的就是写下去的。
    pub fn prefix(&self) -> String {
        match &self.kind {
            Kind::Heading(n) => format!("{} ", "#".repeat(*n as usize)),
            Kind::Item { number, task, .. } => {
                // 用户原来的符号；种类变了（无序 ↔ 有序）时取那一种的默认。
                let marker = match number {
                    None => format!("{} ", if matches!(self.marker, '*' | '+') { self.marker } else { '-' }),
                    Some(n) => format!("{n}{} ", if self.marker == ')' { ')' } else { '.' }),
                };
                let check = match task {
                    Some(true) => "[x] ",
                    Some(false) => "[ ] ",
                    None => "",
                };
                format!("{marker}{check}")
            }
            Kind::Quote => "> ".to_string(),
            _ => String::new(),
        }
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
            // HTML 块（整块都是 HTML 原文）：原样写，行首规则也不过（`-->` 不能变成 `\-->`）。
            Kind::Para if self.spans.len() == 1 && self.spans[0].mark == Inline::Html && self.spans[0].range == (0..self.text.len()) => self.text.clone(),
            Kind::Para if self.indent > 0 => format!("{}{}", "\u{3000}".repeat(self.indent as usize), lines("\n")),
            Kind::Para => lines("\n"),
            Kind::Heading(_) => {
                let mut t = lead(&inline().replace('\n', " "));
                // 结尾的 `#` 会被当成标题的收尾符号去掉。
                if t.ends_with('#') {
                    t.insert(t.len() - 1, '\\');
                }
                format!("{}{t}", self.prefix())
            }
            Kind::Item { .. } => {
                // 续行对齐到符号后面（不算待办方框）。
                let pad = " ".repeat(self.prefix().trim_end_matches("[ ] ").trim_end_matches("[x] ").len());
                format!("{}{}", self.prefix(), lines(&format!("\n{indent}{pad}")))
            }
            Kind::Quote => format!("{}{}", self.prefix(), lines("\n> ")),
            Kind::Code { lang } => {
                let fence = "`".repeat(longest_run(&self.text, '`').max(2) + 1);
                format!("{fence}{lang}\n{}\n{fence}", self.text)
            }
            Kind::Table => self.text.clone(),
            Kind::Image { dest } => format!("![{}]({dest})", escape(&self.text)),
            Kind::Rule => "---".to_string(),
            // 空行块不是字：n 个换行由 `join` 写（紧跟在上一块后面，后一块照常隔一个空行）。
            Kind::Gap { .. } => String::new(),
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
        // 空行块自己没有原文时写 n 个换行。
        let written = |at: &str| match p.draft.kind {
            Kind::Gap { lines } => "\n".repeat(lines),
            _ => p.draft.write_at(at),
        };
        // 这块所在行的行首缩进：空白里最后一个换行后面那截（第一块前面没有换行，就是调用方给的那段）。
        let at = match gap.rfind('\n') {
            Some(n) => gap[n + 1..].to_string(),
            None if i == 0 => indent.to_string(),
            None => String::new(),
        };
        let text = p.orig.map_or_else(|| written(&at), str::to_string);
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

/// 两块之间写什么：同一串列表的相邻项一个换行加 indent（下一项该有的缩进），别的空一行；空行块前面不隔。
pub fn gap(prev: &Kind, next: &Kind, indent: &str) -> String {
    // 空行块紧跟上一块（它自己的 n 个换行就是多出的空行），后一块照常隔一个空行。
    if matches!(next, Kind::Gap { .. }) {
        String::new()
    } else if matches!(prev, Kind::Item { .. }) && matches!(next, Kind::Item { .. }) { format!("\n{indent}") } else { "\n\n".to_string() }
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

/// 列表项原文开头的符号（`- x` → `-`，`3) x` → `)`）；不是列表项的原文给 `-`。
fn marker_of(src: &str) -> char {
    let t = src.trim_start();
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    match t[digits..].chars().next() {
        Some(c @ ('-' | '*' | '+')) if digits == 0 => c,
        Some(c @ ('.' | ')')) if digits > 0 => c,
        _ => '-',
    }
}

fn inline(s: &str, m: Option<&Inline>) -> String {
    let Some(m) = m else { return escape(s) };
    let (open, close) = delims(s, m);
    // 代码、公式、双链、HTML 里的字原样写；加粗、斜体、删除线、链接文字里的符号转义。
    let body = if matches!(m, Inline::Strong | Inline::Emph | Inline::StrongEmph | Inline::Strike | Inline::Link(_)) { escape(s) } else { s.to_string() };
    format!("{open}{body}{close}")
}

/// 一段行内标记两头的符号（s 是标记里的字：代码的反引号数、双链要不要写别名看它）。写回和编辑页露出符号共用。
pub fn delims(s: &str, m: &Inline) -> (String, String) {
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    match m {
        Inline::Strong => pair("**", "**"),
        Inline::Emph => pair("*", "*"),
        Inline::StrongEmph => pair("***", "***"),
        Inline::Strike => pair("~~", "~~"),
        Inline::Html => pair("", ""),
        Inline::Code => {
            let ticks = "`".repeat(longest_run(s, '`') + 1);
            // 内容以反引号开头或结尾时两边各空一格，CommonMark 读的时候会去掉。
            let pad = if s.starts_with('`') || s.ends_with('`') { " " } else { "" };
            (format!("{ticks}{pad}"), format!("{pad}{ticks}"))
        }
        Inline::Math { display: false } => pair("$", "$"),
        Inline::Math { display: true } => pair("$$", "$$"),
        Inline::Wiki(t) if t == s => pair("[[", "]]"),
        Inline::Wiki(t) => (format!("[[{t}|"), "]]".to_string()),
        Inline::Link(u) => ("[".to_string(), format!("]({u})")),
    }
}

/// 普通字里会被读成标记的符号前面加反斜杠（`&` 也转：不然字里的 `&amp;` 读回来变成 `&`）。
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '*' | '_' | '~' | '`' | '[' | ']' | '$' | '<' | '&') {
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

/// 正文里第 idx 条待办（`- [ ]` / `- [x]`，按出现顺序）翻成另一个完成态：返回（被换掉的字节范围，原字，新字）。
/// 只重写这一块，别处一个字不动；idx 越界、或改完和原来一样就是 None。
pub fn toggle_task(body: &str, idx: usize) -> Option<(Range<usize>, String, String)> {
    let blocks = crate::markdown::parse(body);
    let b = blocks.iter().filter(|b| matches!(b.kind, Kind::Item { task: Some(_), .. })).nth(idx)?;
    let range = b.src.start..b.src.start + body[b.src.clone()].trim_end().len();
    let old = body[range.clone()].to_string();
    let mut draft = Draft::read(b, body);
    if let Kind::Item { task: Some(done), .. } = &mut draft.kind {
        *done = !*done;
    }
    let line = body[..range.start].rfind('\n').map_or(0, |i| i + 1);
    let pre = &body[line..range.start];
    let indent = if pre.trim().is_empty() { pre } else { "" };
    let part = Part { draft: &draft, orig: None, gap: None };
    let new: String = join(&[part], indent).into_iter().map(|(g, t)| g + &t).collect();
    (new != old).then_some((range, old, new))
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
        for b in parse(src).iter().filter(|b| !matches!(b.kind, Kind::Para | Kind::Gap { .. })) {
            let d = Draft::read(b, src);
            let again = parse(&d.write());
            assert_eq!(Draft::read(&again[0], &d.write()).text, d.text, "{:?}", b.kind);
            // 列表项单独写出来是顶层（层级在原文的缩进里，那段不归这一块）。
            if !matches!(b.kind, Kind::Item { .. }) {
                assert_eq!(again[0].kind, b.kind);
            }
        }
    }

    /// 空行块写回：n 个换行，后一块照常隔一个空行，读回来还是 Gap{n}、其它块不变（LF、CRLF 的原文读出来的块也一样）。
    #[test]
    fn gap_round_trips() {
        for n in 1..5usize {
            let drafts = [Draft::new(Kind::Para, "上"), Draft::new(Kind::Gap { lines: n }, &"\n".repeat(n - 1)), Draft::new(Kind::Para, "下")];
            let md = write(&drafts);
            assert_eq!(md, format!("上{}下", "\n".repeat(n + 2)));
            let kinds: Vec<Kind> = parse(&md).into_iter().map(|b| b.kind).collect();
            assert_eq!(kinds, [Kind::Para, Kind::Gap { lines: n }, Kind::Para]);
            let crlf = md.replace("\n", "\r\n");
            let back: Vec<Draft> = parse(&crlf).iter().map(|b| Draft::read(b, &crlf)).collect();
            assert_eq!(back[1].kind, Kind::Gap { lines: n });
            assert_eq!(write(&back[..]), md);
        }
    }

    /// 文末空行块：文件 = 块写出来 + 收尾一个换行；读回来是尾 Gap{n}，再写一字不差。
    #[test]
    fn trailing_gap_round_trips() {
        for n in 1..5usize {
            let drafts = [Draft::new(Kind::Para, "上"), Draft::new(Kind::Gap { lines: n }, &"\n".repeat(n - 1))];
            let file = write(&drafts) + "\n";
            assert_eq!(file, format!("上{}", "\n".repeat(n + 1)));
            let bs = parse(&file);
            assert_eq!(bs.iter().map(|b| b.kind.clone()).collect::<Vec<_>>(), [Kind::Para, Kind::Gap { lines: n }]);
            let back: Vec<Draft> = bs.iter().map(|b| Draft::read(b, &file)).collect();
            assert_eq!(write(&back) + "\n", file);
        }
    }

    #[test]
    fn shortcuts_turn_into_blocks() {
        let mut d = Draft::new(Kind::Para, "## 小节");
        assert_eq!(d.shortcut(), Some(3));
        assert_eq!((d.kind.clone(), d.write()), (Kind::Heading(2), "## 小节".into()));
        let mut d = Draft::new(Kind::Para, "[] 买菜");
        d.shortcut();
        assert_eq!(d.write(), "- [ ] 买菜");
        let d = Draft::new(Kind::Item { depth: 0, number: None, task: None }, "b");
        assert_eq!(write(&[d.clone(), d]), "- b\n- b");
    }

    /// 写出再读回：块的种类（含列表层级、序号、待办）和字都不变；字里行首像块开头的符号不会变成别的块。
    #[test]
    fn write_then_read_keeps_kinds_and_text() {
        let d = Draft::new;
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

    /// 改过的块按 draft 重写，再读回来：种类、字、行内标记都不变（又粗又斜不掉成加粗），列表项的符号照原样，HTML 块一个字不动。
    #[test]
    fn rewritten_blocks_read_back_the_same() {
        let src = "***粗斜*** 和 **_也是_** 还有 a<br>b\n\n* 星号\n* 第二项\n\n+ 加号\n\n3) 括号\n\n<!-- 注释\n- 不是列表\n-->\n\n- [x] *斜* 做完\n";
        let blocks = parse(src);
        for b in &blocks {
            let d = Draft::read(b, src);
            let md = d.write();
            let again = parse(&md);
            assert_eq!(again.len(), 1, "{md}");
            assert_eq!((&again[0].kind, &again[0].runs), (&b.kind, &b.runs), "\n{md}");
            if matches!(b.kind, Kind::Item { .. }) {
                assert_eq!(md.chars().next(), src[b.src.clone()].chars().next().filter(|c| !c.is_ascii_digit()).or(Some('3')), "符号照原样：{md}");
            }
        }
        let html = blocks.iter().find(|b| b.plain().starts_with("<!--")).unwrap();
        assert_eq!(Draft::read(html, src).write(), src[html.src.clone()].trim_end());
        // 加粗再斜体叠成又粗又斜，去掉加粗剩斜体。
        let mut d = Draft::new(Kind::Para, "字");
        d.toggle(0..3, Inline::Strong);
        d.toggle(0..3, Inline::Emph);
        assert_eq!(d.write(), "***字***");
        d.toggle(0..3, Inline::Strong);
        assert_eq!(d.write(), "*字*");
    }

    /// 翻第 idx 条待办：只换那一行（缩进照旧），别的行不动；越界不动。
    #[test]
    fn toggling_a_task_rewrites_only_that_line() {
        let body = "前言\n\n- [ ] 一\n  - [x] 二\n";
        let (range, old, new) = toggle_task(body, 1).unwrap();
        assert_eq!((old.as_str(), new.as_str()), ("- [x] 二", "- [ ] 二"));
        assert_eq!(&body[range], "- [x] 二");
        assert_eq!(toggle_task(body, 0).unwrap().2, "- [x] 一");
        assert!(toggle_task(body, 2).is_none());
    }
}
