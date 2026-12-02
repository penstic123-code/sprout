//! Markdown 的唯一读法：正文 → 块列表，块里是行内片段。检索切块、卡片内容槽、聊天、双链都从这里取，
//! 各自只把块映射成自己的东西，不再自己解析。只读不写：编辑页往回写一块在 markdown_write.rs。
//!
//! 解析交给 pulldown-cmark（CommonMark，外加任务项、公式、双链三个扩展）。块是平的一列：
//! 引用整段收成一块（里面的列表、代码都当引用的文字）；列表项每项一块，嵌套的子项另成一块、层级加一。
//! 每块带它在原文里的字节范围，检索切块靠它取原文、双链改名靠它定位。

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, LinkType, Options, Parser, Tag, TagEnd};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Para,
    /// 标题级别 1–6。
    Heading(u8),
    /// 列表项：层级（顶层 0）、有序列表里的序号、任务项勾没勾（不是任务项就 None）。
    Item { depth: u8, number: Option<u64>, task: Option<bool> },
    Quote,
    /// 代码块：围栏后面写的语言（第一个词），没写或缩进代码块是空串。
    Code { lang: String },
    /// GFM 表格：runs 存规范化的管道表格原文，渲染时按 `table_cells` 拆格画表，编辑时切等宽源码。
    Table,
    /// 单独成段的图片：目标原样（尖括号、标题已去掉，`%20` 这类没解）。行内夹在文字里的图片只留说明文字。
    Image { dest: String },
    Rule,
    /// 两块之间多出来的空行（用户按回车留的空，画涂鸦用）：正常分隔是一个空行，多的 n 行才是它。
    /// src 是这 n 个换行的字节范围（从上一块结尾起）；没有字、不能选中，只能在里面打字（变成段落）或退格（缩短）。
    Gap { lines: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Plain,
    Emph,
    Strong,
    /// 又粗又斜（`***x***`、`**_x_**`）：单独一种，写回时两样都还在。
    StrongEmph,
    /// 删除线（`~~x~~`）。
    Strike,
    Code,
    /// `$…$` 和 `$$…$$`；display 是后一种。
    Math { display: bool },
    /// 双链 `[[标题|别名]]`、`[[标题#小节]]`：范围是原文里"标题"那一截（改名就改它），文字是显示的那段。
    /// 显示文字里夹着行内代码时，同一条双链会切成几段、范围相同。
    Wiki(Range<usize>),
    /// 普通链接，带目标网址。
    Link(String),
    /// HTML 原文（`<!-- 注释 -->` 这类 HTML 块、行内的 `<br>`）：显示成字，写回时原样写、不转义。
    Html,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub mark: Mark,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub kind: Kind,
    /// 软换行、引用和列表项里的分段都是 `\n`；怎么接（加不加空格）由调用方定。
    pub runs: Vec<Run>,
    /// 在传进来的原文里的字节范围（含 BOM 时也按原文算）。
    pub src: Range<usize>,
    /// 段落大纲缩进层级（0–8，Markdown 里用行首全角空格 `\u{3000}` 存盘，读回后剥离到这一字段）。
    pub indent: u8,
}

impl Block {
    /// 去掉所有标记后的纯文字。
    pub fn plain(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }

    /// 按 `\n` 切成行，每行还是带标记的片段。
    pub fn lines(&self) -> Vec<Vec<Run>> {
        let mut out = vec![Vec::new()];
        for r in &self.runs {
            for (i, piece) in r.text.split('\n').enumerate() {
                if i > 0 {
                    out.push(Vec::new());
                }
                if !piece.is_empty() {
                    out.last_mut().expect("至少一行").push(Run { mark: r.mark.clone(), text: piece.to_string() });
                }
            }
        }
        out
    }
}

/// 两块之间隔着空行吗（`\r\n` 也算换行）。检索按它把相邻的块并成一段、卡片按它在块间留空行。调用方先把空行块（`Kind::Gap`）滤掉：
/// 两个相邻的真块之间隔着几个空行都算"隔着"。
pub fn blank_between(src: &str, a: &Block, b: &Block) -> bool {
    src[a.src.start..b.src.start].trim_end_matches([' ', '\t']).replace("\r\n", "\n").ends_with("\n\n")
}

const OPTS: Options = Options::ENABLE_TASKLISTS.union(Options::ENABLE_MATH).union(Options::ENABLE_WIKILINKS).union(Options::ENABLE_STRIKETHROUGH).union(Options::ENABLE_TABLES);

/// 正文里的一个链接或图片（双链、`![[嵌入]]`、`[文字](目标)`、`![说明](目标)`）：导入改写别处笔记的链接用。
#[derive(Clone, Debug, PartialEq)]
pub struct Ref {
    /// 整个链接在原文里的字节范围（含 `!` 和括号）。
    pub src: Range<usize>,
    /// 目标原文：双链是 `|` 前面那段（含 `#小节`），普通链接是网址或路径（尖括号已去掉，`%20` 没解）。
    pub dest: String,
    /// 带 `!` 的：嵌入或图片。
    pub embed: bool,
    pub wiki: bool,
}

/// 按出现顺序列出正文里的链接和图片；代码里的不算（同 `parse`）。套在链接里的图片只留外层那个，范围不重叠。
pub fn refs(src: &str) -> Vec<Ref> {
    let mut out: Vec<Ref> = Vec::new();
    for (ev, range) in Parser::new_ext(src, OPTS).into_offset_iter() {
        let (link_type, dest, embed) = match ev {
            Event::Start(Tag::Link { link_type, dest_url, .. }) => (link_type, dest_url, false),
            Event::Start(Tag::Image { link_type, dest_url, .. }) => (link_type, dest_url, true),
            _ => continue,
        };
        if out.last().is_some_and(|r| r.src.end > range.start) {
            continue;
        }
        out.push(Ref { src: range, dest: dest.to_string(), embed, wiki: matches!(link_type, LinkType::WikiLink { .. }) });
    }
    out
}

pub fn parse(src: &str) -> Vec<Block> {
    // BOM 不进解析，范围仍按原文算，这样双链改名能直接在原文上替换。`\r\n` 交给解析器认，出来的文字里去掉 `\r`。
    let skip = if src.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
    let mut r = Reader { src, ..Reader::default() };
    for (ev, range) in Parser::new_ext(&src[skip..], OPTS).into_offset_iter() {
        r.event(ev, range.start + skip..range.end + skip);
    }
    with_gaps(src, r.out)
}

/// 相邻两块之间超出正常分隔（一个空行 = 两个换行）的换行数 n > 0 时，插一块 `Gap { lines: n }`。
/// 开头的空行不算；结尾的见循环后；两块间夹着别的字（不是纯空白）或两块重叠（父列表项带着子项）时不插。
fn with_gaps(src: &str, blocks: Vec<Block>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::with_capacity(blocks.len());
    for b in blocks {
        if let Some(a) = out.last() {
            let end = a.src.start + src[a.src.clone()].trim_end().len();
            let region = src.get(end..b.src.start).filter(|r| r.trim().is_empty());
            let newlines = region.map_or(0, |r| r.matches('\n').count());
            if newlines > 2 {
                let n = newlines - 2;
                let upto = region.and_then(|r| r.match_indices('\n').nth(n - 1)).map_or(end, |(i, _)| end + i + 1);
                out.push(Block { kind: Kind::Gap { lines: n }, runs: Vec::new(), src: end..upto, indent: 0 });
            }
        }
        out.push(b);
    }
    // 文末：最后一块后面除了收尾那一个换行，再多的空行也是一块 Gap（段末回车留白，涂鸦用）。
    if let Some(a) = out.last() {
        let end = a.src.start + src[a.src.clone()].trim_end().len();
        let region = src.get(end..).filter(|r| r.trim().is_empty()).unwrap_or("");
        let n = region.matches('\n').count().saturating_sub(1);
        if n > 0 {
            let upto = region.match_indices('\n').nth(n - 1).map_or(end, |(i, _)| end + i + 1);
            out.push(Block { kind: Kind::Gap { lines: n }, runs: Vec::new(), src: end..upto, indent: 0 });
        }
    }
    out
}

/// 卡面摘要用的正文开头：非空、`keep` 要的行，行首尾去空白，标题只留字（`##` 这类记号不上卡面）；
/// 攒够 chars 个字所需的行就停。只解析开头这一段：对话卡正文可以很长，取卡面有的在界面线程上。
pub fn lead_lines(src: &str, chars: usize, keep: impl Fn(&str) -> bool) -> Vec<String> {
    let (mut end, mut got) = (0, 0);
    for line in src.split_inclusive('\n') {
        end += line.len();
        let t = line.trim();
        if !t.is_empty() && keep(t) {
            // 标题记号去掉后字会变少，多取一倍。
            got += t.chars().count();
            if got >= chars.saturating_mul(2) {
                break;
            }
        }
    }
    let mut head = src[..end].to_string();
    // 从后往前换，前面各块的范围才不动。哪几行算标题只听解析器的（代码块里的 `#` 不是）。
    for b in parse(&head).iter().rev().filter(|b| matches!(b.kind, Kind::Heading(_))) {
        head.replace_range(b.src.clone(), &format!("{}\n", b.plain()));
    }
    head.lines().map(str::trim).filter(|l| !l.is_empty() && keep(l)).map(str::to_string).collect()
}

/// 一行是不是 GFM 表格分隔行（如 `| --- | :---: |` 或 `--- | ---`）。
pub fn is_table_sep(line: &str) -> bool {
    let t = line.trim();
    if !t.contains('-') || !t.contains('|') {
        return false;
    }
    let cells = split_table_row(t);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let s = c.trim().trim_start_matches(':').trim_end_matches(':');
            !s.is_empty() && s.bytes().all(|b| b == b'-')
        })
}

/// 把一行管道表格拆成各格文字（去掉首尾 `|`，认 `\|` 转义）。
pub fn split_table_row(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').filter(|s| !s.ends_with('\\')).unwrap_or(t);
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut esc = false;
    for ch in t.chars() {
        if esc {
            cur.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '|' {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if esc {
        cur.push('\\');
    }
    out.push(cur.trim().to_string());
    out
}

/// 解析表格块的原文为（表头单元格列表，数据行列表），每格按行内 Markdown 拆成 `Run`。
pub fn table_cells(raw: &str) -> Option<(Vec<Vec<Run>>, Vec<Vec<Vec<Run>>>)> {
    let lines: Vec<&str> = raw.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.len() < 2 || !is_table_sep(lines[1]) {
        return None;
    }
    let head_raw = split_table_row(lines[0]);
    let cols = head_raw.len();
    if cols == 0 {
        return None;
    }
    let inline = |cell: &str| -> Vec<Run> {
        if cell.is_empty() {
            return Vec::new();
        }
        let probe = format!("x {cell}");
        let mut runs = parse(&probe).into_iter().next().map(|b| b.runs).unwrap_or_default();
        if let Some(first) = runs.first_mut()
            && let Some(rest) = first.text.strip_prefix("x ")
        {
            first.text = rest.to_string();
        }
        runs.retain(|r| !r.text.is_empty());
        runs
    };
    let headers: Vec<Vec<Run>> = head_raw.iter().map(|c| inline(c)).collect();
    let rows: Vec<Vec<Vec<Run>>> = lines[2..]
        .iter()
        .map(|l| {
            let mut cs = split_table_row(l);
            cs.resize(cols, String::new());
            cs.truncate(cols);
            cs.iter().map(|c| inline(c)).collect()
        })
        .collect();
    Some((headers, rows))
}

#[derive(Default)]
struct Reader<'a> {
    src: &'a str,
    out: Vec<Block>,
    /// 正在填的块。引用、列表项是"容器"：里面再起的段落接在它后面，不另起块。
    cur: Option<Block>,
    quote: usize,
    table: usize,
    /// 每层列表下一项的序号（无序列表是 None）。
    lists: Vec<Option<u64>>,
    emph: usize,
    strong: usize,
    strike: usize,
    links: Vec<Mark>,
    /// 当前段落里的图片：目标和说明文字。段落里除了图片没别的字，就拆成图片块。
    images: Vec<(String, String)>,
    image: Option<(String, String)>,
    /// 当前段落里有图片以外的字。
    words: bool,
}

impl Reader<'_> {
    fn event(&mut self, ev: Event, range: Range<usize>) {
        if self.table > 0 {
            if matches!(ev, Event::End(TagEnd::Table)) {
                self.table -= 1;
                if self.table == 0 {
                    self.close(range.end);
                }
            }
            return;
        }
        match ev {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag, range),
            Event::Text(t) => self.text(&t, None),
            Event::Code(t) => self.text(&t, Some(Mark::Code)),
            Event::InlineMath(t) => self.text(&t, Some(Mark::Math { display: false })),
            Event::DisplayMath(t) => self.text(&t, Some(Mark::Math { display: true })),
            Event::Html(t) | Event::InlineHtml(t) => self.text(&t, Some(Mark::Html)),
            Event::SoftBreak | Event::HardBreak => self.text("\n", None),
            Event::Rule if self.cur.is_none() => self.out.push(Block { kind: Kind::Rule, runs: Vec::new(), src: range, indent: 0 }),
            Event::TaskListMarker(done) => {
                if let Some(Block { kind: Kind::Item { task, .. }, .. }) = &mut self.cur {
                    *task = Some(done);
                }
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag, range: Range<usize>) {
        match tag {
            Tag::Emphasis => self.emph += 1,
            Tag::Strong => self.strong += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { link_type: LinkType::WikiLink { .. }, dest_url, .. } => {
                // 目标只取 `#` 前面；`[[` 两个字节之后就是它。空目标（`[[#小节]]`）不算双链。
                let len = dest_url.find('#').unwrap_or(dest_url.len());
                let at = range.start + 2;
                self.links.push(if len > 0 { Mark::Wiki(at..at + len) } else { Mark::Plain });
                // 先放一段空的：`[[标题|]]` 没有显示文字，也得留下这条双链。
                self.text("", None);
            }
            Tag::Link { dest_url, .. } => self.links.push(Mark::Link(dest_url.to_string())),
            Tag::Image { dest_url, .. } => self.image = Some((dest_url.to_string(), String::new())),
            // 引用里的一切都收进引用这一块。
            Tag::BlockQuote(_) => {
                if self.quote == 0 {
                    self.open(Kind::Quote, range);
                }
                self.quote += 1;
            }
            _ if self.quote > 0 => self.separate(),
            Tag::List(first) => {
                // 嵌套列表开始：外层这一项到这里为止，子项各成一块。
                self.close(range.start);
                self.lists.push(first);
            }
            Tag::Item => {
                let depth = self.lists.len().saturating_sub(1) as u8;
                let number = self.lists.last_mut().and_then(|n| n.as_mut()).map(|n| {
                    *n += 1;
                    *n - 1
                });
                self.open(Kind::Item { depth, number, task: None }, range);
            }
            Tag::Paragraph | Tag::Heading { .. } if self.cur.is_some() => self.separate(),
            Tag::Paragraph | Tag::HtmlBlock => self.open(Kind::Para, range),
            Tag::Heading { level, .. } => self.open(Kind::Heading(level as u8), range),
            Tag::CodeBlock(kind) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info.split_whitespace().next().unwrap_or("").to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.open(Kind::Code { lang }, range);
            }
            Tag::Table(_) => {
                self.open(Kind::Table, range.clone());
                let raw = self.src[range].replace('\r', "");
                let trimmed = raw.trim_end().to_string();
                if let Some(b) = self.cur.as_mut() {
                    b.runs.push(Run { mark: Mark::Plain, text: trimmed });
                }
                self.table += 1;
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd, range: Range<usize>) {
        match tag {
            TagEnd::Emphasis => self.emph -= 1,
            TagEnd::Strong => self.strong -= 1,
            TagEnd::Strikethrough => self.strike -= 1,
            TagEnd::Link => {
                self.links.pop();
            }
            TagEnd::Image => {
                self.images.extend(self.image.take());
            }
            TagEnd::BlockQuote(_) => {
                self.quote -= 1;
                if self.quote == 0 {
                    self.close(range.end);
                }
            }
            _ if self.quote > 0 => {}
            TagEnd::List(_) => {
                self.lists.pop();
            }
            TagEnd::Item => self.close(range.end),
            // 列表项里的段落接在项上，项结束时才收。
            TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::HtmlBlock | TagEnd::CodeBlock
                if !matches!(self.cur, Some(Block { kind: Kind::Item { .. }, .. })) =>
            {
                self.close(range.end)
            }
            _ => {}
        }
    }

    fn open(&mut self, kind: Kind, range: Range<usize>) {
        self.close(range.start);
        self.cur = Some(Block { kind, runs: Vec::new(), src: range, indent: 0 });
    }

    /// 容器里另起一段：前面有字、且还没换行，就隔一个换行。
    fn separate(&mut self) {
        if self.cur.as_ref().and_then(|b| b.runs.last()).is_some_and(|r| !r.text.ends_with('\n')) {
            self.text("\n", None);
        }
    }

    fn close(&mut self, end: usize) {
        let Some(mut b) = self.cur.take() else { return };
        b.src.end = end;
        let images = std::mem::take(&mut self.images);
        let words = std::mem::take(&mut self.words);
        // 代码块、HTML 块的文字带着行尾换行。
        if let Some(last) = b.runs.last_mut() {
            last.text.truncate(last.text.trim_end_matches('\n').len());
        }
        if b.kind == Kind::Para && !images.is_empty() && !words {
            let src = b.src;
            self.out.extend(images.into_iter().map(|(dest, alt)| Block {
                kind: Kind::Image { dest },
                runs: if alt.is_empty() { Vec::new() } else { vec![Run { mark: Mark::Plain, text: alt }] },
                src: src.clone(),
                indent: 0,
            }));
        } else {
            if b.kind == Kind::Para
                && let Some(first) = b.runs.first_mut()
                && first.mark == Mark::Plain
            {
                let n = first.text.chars().take_while(|&c| c == '\u{3000}').take(8).count();
                if n > 0 {
                    first.text.drain(..n * '\u{3000}'.len_utf8());
                    if first.text.is_empty() {
                        b.runs.remove(0);
                    }
                    b.indent = n as u8;
                }
            }
            self.out.push(b);
        }
    }

    fn text(&mut self, text: &str, mark: Option<Mark>) {
        let text = text.replace('\r', "");
        if let Some((_, alt)) = &mut self.image {
            // 图片说明文字也照常进段落：段落里还有别的字时，图片就只剩这段文字。
            alt.push_str(&text);
        } else if !text.trim().is_empty() {
            self.words = true;
        }
        let mark = mark.unwrap_or_else(|| match self.links.last() {
            Some(m) => m.clone(),
            None if self.strike > 0 => Mark::Strike,
            None if self.strong > 0 && self.emph > 0 => Mark::StrongEmph,
            None if self.strong > 0 => Mark::Strong,
            None if self.emph > 0 => Mark::Emph,
            None => Mark::Plain,
        });
        let Some(b) = self.cur.as_mut() else { return };
        match b.runs.last_mut() {
            Some(r) if r.mark == mark => r.text.push_str(&text),
            _ => b.runs.push(Run { mark, text }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_inlines_and_ranges() {
        // BOM、CRLF、嵌套列表、任务项、引用、单独成段的图片、代码块、公式、双链（代码里的不算）。
        let s = "\u{feff}# 标题\r\n第一段 **粗** 和 [[猫|小猫]] `[[不算]]`\r\n\r\n- [x] 做饭\r\n  1. 子项\r\n\r\n> 引用 [[狗#a]]\r\n\r\n![图](<a b.png> \"t\")\r\n\r\n```rust\r\nfn a() {}\r\n```\r\n\r\n$$x^2$$\r\n";
        let bs = parse(s);
        let kinds: Vec<_> = bs.iter().map(|b| b.kind.clone()).collect();
        assert_eq!(
            kinds,
            vec![
                Kind::Heading(1),
                Kind::Para,
                Kind::Item { depth: 0, number: None, task: Some(true) },
                Kind::Item { depth: 1, number: Some(1), task: None },
                Kind::Quote,
                Kind::Image { dest: "a b.png".into() },
                Kind::Code { lang: "rust".into() },
                Kind::Para,
            ]
        );
        assert_eq!(bs[1].runs[3], Run { mark: Mark::Wiki(37..40), text: "小猫".into() });
        assert_eq!(&s[37..40], "猫");
        assert_eq!(bs[1].runs[5].mark, Mark::Code);
        assert_eq!(bs[6].plain(), "fn a() {}");
        assert_eq!(bs[7].runs, vec![Run { mark: Mark::Math { display: true }, text: "x^2".into() }]);
        assert!(!blank_between(s, &bs[0], &bs[1]) && blank_between(s, &bs[1], &bs[2]));
    }

    /// 两块之间多出的空行是一块 Gap：n 行、范围是那 n 个换行（CRLF 也一样）；文末收尾换行之外的空行同样是 Gap，开头的空行不算。
    #[test]
    fn extra_blank_lines_are_a_gap() {
        for eol in ["\n", "\r\n"] {
            for n in 0..4usize {
                let s = format!("a{eol}{eol}{}b{eol}", eol.repeat(n));
                let kinds: Vec<Kind> = parse(&s).into_iter().map(|b| b.kind).collect();
                let want = if n == 0 { vec![Kind::Para, Kind::Para] } else { vec![Kind::Para, Kind::Gap { lines: n }, Kind::Para] };
                assert_eq!(kinds, want, "n={n} {eol:?}");
                if n > 0 {
                    assert_eq!(&s[parse(&s)[1].src.clone()], eol.repeat(n));
                }
            }
        }
        // 开头空行不算；文末收尾换行之外的空行是尾 Gap，范围是前 n 个换行，最后留一个收尾换行。
        assert_eq!(parse("\n\n\na\n").len(), 1);
        for eol in ["\n", "\r\n"] {
            assert_eq!(parse(&format!("a{eol}")).len(), 1);
            for n in 1..4usize {
                let s = format!("a{eol}{}", eol.repeat(n));
                let bs = parse(&s);
                assert_eq!(bs.iter().map(|b| b.kind.clone()).collect::<Vec<_>>(), [Kind::Para, Kind::Gap { lines: n }], "n={n} {eol:?}");
                assert_eq!(&s[bs[1].src.clone()], eol.repeat(n));
            }
        }
    }

    #[test]
    fn table_parses_and_splits_cells() {
        let md = "| 名称 | 数量 |\n| --- | :---: |\n| **苹果** | `3` |\n| 香蕉 | ~~2~~ |\n";
        let bs = parse(md);
        assert_eq!(bs.len(), 1);
        assert_eq!(bs[0].kind, Kind::Table);
        let (head, rows) = table_cells(&bs[0].plain()).expect("应解析出表头和行");
        assert_eq!(head.len(), 2);
        assert_eq!(head[0][0].text, "名称");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][0][0], Run { mark: Mark::Strong, text: "苹果".into() });
        assert_eq!(rows[0][1][0], Run { mark: Mark::Code, text: "3".into() });
        assert_eq!(rows[1][1][0], Run { mark: Mark::Strike, text: "2".into() });
    }
}
