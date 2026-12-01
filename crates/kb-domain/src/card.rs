//! 闪卡写法：一篇闪卡笔记的正文 → 一张张卡（design/recall.md「题型和闪卡写法」）。纯函数，不碰存储。
//! 单位是"段组"：连着的非空行，空行断开；代码块、`$$` 公式不算（区域取自 markdown::parse，不自己认围栏）。
//! 段组末行的 ` ^xxxx` 是卡片 id（Obsidian 的块引用），卡的身份 = (笔记 id, 卡片 id)，所以改了字复习记录还在。
//! 写法都挑 Markdown / Obsidian 里本来就读得通的：`?` 单独一行、`::`、列表项前的 `(x)`、荧光笔 `==…==`。

use std::collections::HashSet;
use std::ops::Range;

use serde::Serialize;

use crate::{
    fnv64,
    markdown::{self, Kind, Mark},
};

/// 题型。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Type {
    /// 问答：想一想，揭开对照。
    Qa,
    /// 作答：自己写下答案再对照。
    Write,
    /// 选择：可以多个对。
    Choice,
    /// 填空：一段里全部 `==…==` 一起挖空。
    Cloze,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Choice {
    pub text: String,
    pub correct: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Card {
    /// 队列和 `review` 认卡用的键：写了 id 就是 id；没写是 `#` + 段组原文的 FNV（临时的，字一改就变）；整篇一张卡是空串。
    pub key: String,
    pub kind: Type,
    /// 问题；写法里问题是空的就用笔记标题。填空题是挖了空的那段。
    pub question: String,
    /// 答案；选择题是解析（可空），填空题是没挖空的那段。
    pub answer: String,
    pub options: Vec<Choice>,
    pub blanks: Vec<String>,
    /// 还没有 id、第一次复习时要补 id 的位置（正文里的字节范围）：末行行尾（空范围），或重复的那个 ` ^id`（换掉）。
    pub tail: Option<Range<usize>>,
}

impl Card {
    /// 补了 id 之后的正文：在 `tail` 写 ` ^id`。只在复习那次操作里调，读的时候从不写。
    pub fn with_id(&self, body: &str, id: &str) -> Option<String> {
        let t = self.tail.clone()?;
        Some(format!("{} ^{id}{}", &body[..t.start], &body[t.end..]))
    }
}

/// 笔记里还没用过的 4 位 base36 卡片 id。随机数由调用方给，这里保持纯函数。
pub fn fresh_id(body: &str, mut rand: impl FnMut() -> u64) -> String {
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    loop {
        let mut n = rand();
        let id: String = (0..4)
            .map(|_| {
                let c = DIGITS[(n % 36) as usize] as char;
                n /= 36;
                c
            })
            .collect();
        if !body.contains(&format!("^{id}")) {
            return id;
        }
    }
}

/// 一篇闪卡笔记里的卡，按出现先后。一张也认不出来就整篇一张问答卡（标题问、正文答；没有标题就正文第一行问、其余答）。
pub fn cards(title: &str, body: &str) -> Vec<Card> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for g in groups(body) {
        let (start, last) = (g[0].0, *g.last().expect("段组至少一行"));
        let end = last.0 + last.1.trim_end().len();
        let mut lines: Vec<&str> = g.iter().map(|l| l.1).collect();
        let (key, tail) = match split_id(last.1) {
            Some((cut, id)) => {
                *lines.last_mut().expect("至少一行") = &last.1[..cut];
                // 同一篇里重复的 id：先出现的留着，后面的当没写，补 id 时把它换掉。
                if seen.insert(id) {
                    (id.to_string(), None)
                } else {
                    (hash_key(&body[start..end]), Some(last.0 + cut..end))
                }
            }
            None => (hash_key(&body[start..end]), Some(end..end)),
        };
        if let Some(mut c) = classify(&lines) {
            if c.question.is_empty() {
                c.question = title.to_string();
            }
            out.push(Card { key, tail, ..c });
        }
    }
    if out.is_empty() {
        // 没有标题的卡：正文第一行当问题，其余是答案（不然问题是空的）。
        let (question, answer) = match title.trim() {
            "" => body.trim().split_once('\n').map_or((body.trim(), ""), |(q, a)| (q.trim(), a.trim())),
            t => (t, body.trim()),
        };
        out.push(Card { key: String::new(), kind: Type::Qa, question: question.to_string(), answer: answer.to_string(), options: vec![], blanks: vec![], tail: None });
    }
    out
}

fn hash_key(raw: &str) -> String {
    format!("#{:016x}", fnv64(raw))
}

/// 正文切成段组：每组是 (行首字节位置, 行)，行里不含换行。代码块、单独成段的 `$$` 公式里的行不算，也把段组断开。
fn groups(body: &str) -> Vec<Vec<(usize, &str)>> {
    let skip: Vec<Range<usize>> = markdown::parse(body)
        .into_iter()
        .filter(|b| match &b.kind {
            Kind::Code { .. } => true,
            Kind::Para => b.runs.iter().all(|r| r.mark == (Mark::Math { display: true }) || r.text.trim().is_empty()),
            _ => false,
        })
        .map(|b| b.src)
        .collect();
    let mut out = Vec::new();
    let mut cur: Vec<(usize, &str)> = Vec::new();
    let mut at = 0;
    for raw in body.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\n', '\r']);
        let skipped = skip.iter().any(|r| r.contains(&at) || (r.start < at + line.len() && at < r.end));
        if skipped || line.trim().is_empty() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push((at, line));
        }
        at += raw.len();
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 末行结尾的 `\s^[A-Za-z0-9-]+`：返回切掉它之后的长度和 id。
fn split_id(line: &str) -> Option<(usize, &str)> {
    let t = line.trim_end();
    let p = t.rfind('^')?;
    let id = &t[p + 1..];
    let ws = t[..p].chars().next_back().filter(|c| c.is_whitespace())?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then_some((p - ws.len_utf8(), id))
}

/// 一个段组认成哪种卡（问题还没补标题，键和补 id 位置由调用方填）。认不出来是普通文字。
fn classify(lines: &[&str]) -> Option<Card> {
    let card = |kind, question: String, answer: String| Card { key: String::new(), kind, question, answer, options: vec![], blanks: vec![], tail: None };
    let list = option_list(lines);
    // (1) 单独一行的 `?` / `??`。选择题列表后面的 `?` 行是解析的开头，不归这一条。
    let sep = lines.iter().enumerate().find_map(|(k, l)| separator(l).map(|t| (k, t)));
    if let Some((s, kind)) = sep.filter(|(s, _)| list.as_ref().is_none_or(|(r, _)| *s < r.start)) {
        return Some(card(kind, join(&lines[..s]), join(&lines[s + 1..])));
    }
    // (2) 首行的 `:::`（作答）或 `::` / `：：`（问答），只看第一处；行内代码里的不算。
    let first = mask_code(lines[0]);
    let split = match first.find(":::") {
        Some(p) => Some((Type::Write, p, 3)),
        None => [first.find("::").map(|p| (p, 2)), first.find("：：").map(|p| (p, "：：".len()))].into_iter().flatten().min().map(|(p, n)| (Type::Qa, p, n)),
    };
    if let Some((kind, p, n)) = split {
        let answer = std::iter::once(&lines[0][p + n..]).chain(lines[1..].iter().copied()).collect::<Vec<_>>();
        return Some(card(kind, lines[0][..p].trim().to_string(), join(&answer)));
    }
    // (3) 列表里有 `(x)` 项：选择题。列表前是问题，列表后（去掉开头的 `?` 行）是解析。
    if let Some((r, options)) = list {
        let mut rest = &lines[r.end..];
        if rest.first().is_some_and(|l| separator(l).is_some()) {
            rest = &rest[1..];
        }
        return Some(Card { options, ..card(Type::Choice, join(&lines[..r.start]), join(rest)) });
    }
    // (4) 同一行里成对的 `==…==`：填空，一段一张卡，全部空一起挖。
    let mut blanks = Vec::new();
    let (mut question, mut answer) = (Vec::new(), Vec::new());
    for l in lines {
        let (mut q, mut a, mut from) = (String::new(), String::new(), 0);
        for r in cloze_spans(l) {
            let inner = &l[r.start + 2..r.end - 2];
            q.push_str(&l[from..r.start]);
            q.push_str("____");
            a.push_str(&l[from..r.start]);
            a.push_str(inner);
            blanks.push(inner.to_string());
            from = r.end;
        }
        q.push_str(&l[from..]);
        a.push_str(&l[from..]);
        question.push(q);
        answer.push(a);
    }
    (!blanks.is_empty()).then(|| Card { blanks, ..card(Type::Cloze, question.join("\n").trim().to_string(), answer.join("\n").trim().to_string()) })
}

fn join(lines: &[&str]) -> String {
    lines.join("\n").trim().to_string()
}

/// 只有 `?` / `？`（问答）或 `??` / `？？`（作答）的一行。
fn separator(line: &str) -> Option<Type> {
    match line.trim() {
        "?" | "？" => Some(Type::Qa),
        "??" | "？？" => Some(Type::Write),
        _ => None,
    }
}

/// 第一段带 `(x)` 项的列表：它占的行和选项。列表项是 `- ` `* ` `+ ` 或 `1. ` `1) ` 开头的行。
fn option_list(lines: &[&str]) -> Option<(Range<usize>, Vec<Choice>)> {
    let mut k = 0;
    while k < lines.len() {
        let start = k;
        let mut options = Vec::new();
        while let Some(item) = lines.get(k).and_then(|l| list_item(l)) {
            options.push(option(item));
            k += 1;
        }
        if options.iter().any(|o| o.correct) {
            return Some((start..k, options));
        }
        k = k.max(start + 1);
    }
    None
}

/// 列表项去掉记号后的文字；不是列表项是 None。
fn list_item(line: &str) -> Option<&str> {
    let t = line.trim_start();
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let rest = match t.as_bytes().first()? {
        b'-' | b'*' | b'+' => &t[1..],
        _ if digits > 0 && matches!(t.as_bytes().get(digits), Some(b'.' | b')')) => &t[digits + 1..],
        _ => return None,
    };
    rest.strip_prefix([' ', '\t']).map(str::trim)
}

fn option(item: &str) -> Choice {
    for (mark, correct) in [("(x)", true), ("(X)", true), ("（x）", true), ("（X）", true), ("( )", false), ("（ ）", false)] {
        if let Some(text) = item.strip_prefix(mark) {
            return Choice { text: text.trim().to_string(), correct };
        }
    }
    Choice { text: item.to_string(), correct: false }
}

/// 一行里成对、中间不空的 `==…==`（含两头的 `==`），行内代码里的不算。
fn cloze_spans(line: &str) -> Vec<Range<usize>> {
    let m = mask_code(line);
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(p) = m[from..].find("==").map(|p| p + from) {
        let Some(q) = m[p + 2..].find("==").map(|q| q + p + 2) else { break };
        if line[p + 2..q].trim().is_empty() {
            from = p + 2;
            continue;
        }
        out.push(p..q + 2);
        from = q + 2;
    }
    out
}

/// 行内代码（`` `…` ``，两头反引号个数相同）连同反引号换成空格，字节位置不变：找分隔记号时用。
fn mask_code(line: &str) -> String {
    let b = line.as_bytes();
    let run = |i: usize| b[i..].iter().take_while(|&&c| c == b'`').count();
    let mut out = b.to_vec();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'`' {
            i += 1;
            continue;
        }
        let n = run(i);
        let mut j = i + n;
        let mut close = None;
        while j < b.len() {
            if b[j] == b'`' {
                let m = run(j);
                if m == n {
                    close = Some(j);
                    break;
                }
                j += m;
            } else {
                j += 1;
            }
        }
        match close {
            Some(j) => {
                out[i..j + n].fill(b' ');
                i = j + n;
            }
            None => i += n,
        }
    }
    String::from_utf8(out).expect("整段换成空格，仍是合法 UTF-8")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(body: &str) -> Card {
        let cs = cards("标题", body);
        assert_eq!(cs.len(), 1, "{cs:?}");
        cs.into_iter().next().unwrap()
    }

    #[test]
    fn separator_lines() {
        let c = one("什么是 FSRS？\n?\n一种排期算法 ^ab12");
        assert_eq!((c.kind, c.question.as_str(), c.answer.as_str(), c.key.as_str()), (Type::Qa, "什么是 FSRS？", "一种排期算法", "ab12"));
        assert_eq!(c.tail, None);
        let c = one("写出勾股定理\n？？\na²+b²=c²");
        assert_eq!((c.kind, c.answer.as_str()), (Type::Write, "a²+b²=c²"));
    }

    #[test]
    fn double_colon() {
        let c = one("首都::北京\n也叫燕京");
        assert_eq!((c.kind, c.question.as_str(), c.answer.as_str()), (Type::Qa, "首都", "北京\n也叫燕京"));
        assert_eq!(one("默写:::床前明月光").kind, Type::Write);
        assert_eq!(one("中文：：冒号").question, "中文");
        // 行内代码里的 `::` 不算；问题空了用标题。
        assert_eq!(one("`a::b` 是路径\n\n:: 只有答案").question, "标题");
    }

    #[test]
    fn choice_and_explanation() {
        let c = one("哪些是质数？\n- (x) 2\n- 4\n- (X) 3\n?\n2 和 3 只有两个因数");
        assert_eq!(c.kind, Type::Choice);
        assert_eq!(c.question, "哪些是质数？");
        assert_eq!(c.options.iter().map(|o| (o.text.as_str(), o.correct)).collect::<Vec<_>>(), [("2", true), ("4", false), ("3", true)]);
        assert_eq!(c.answer, "2 和 3 只有两个因数");
        // 只有选项：问题用标题。待办 `- [ ]` 不是选项。
        assert_eq!(one("1. （x）甲\n2. 乙").question, "标题");
        assert_eq!(cards("标题", "- [ ] 买菜\n- [x] 洗碗")[0].key, "");
    }

    #[test]
    fn cloze() {
        let c = one("FSRS 用 ==稳定度== 和 ==难度== 描述记忆\n`a==b==c` 不算");
        assert_eq!(c.kind, Type::Cloze);
        assert_eq!(c.blanks, ["稳定度", "难度"]);
        assert_eq!(c.question, "FSRS 用 ____ 和 ____ 描述记忆\n`a==b==c` 不算");
        assert_eq!(c.answer, "FSRS 用 稳定度 和 难度 描述记忆\n`a==b==c` 不算");
        assert!(c.key.starts_with('#'));
    }

    #[test]
    fn skipped_regions_and_plain_text() {
        let body = "普通文字\n\n```\n问::答\n```\n\n$$\na==b==c\n$$\n\n    q::a\n\n真的::卡 ![[图.png]]";
        let cs = cards("标题", body);
        assert_eq!(cs.len(), 1, "{cs:?}");
        assert_eq!(cs[0].answer, "卡 ![[图.png]]");
    }

    #[test]
    fn ids_tails_and_duplicates() {
        let body = "甲::一 ^k1\n\n乙::二 ^k1\n\n丙::三";
        let cs = cards("标题", body);
        assert_eq!(cs[0].key, "k1");
        assert!(cs[1].key.starts_with('#'), "重复的 id 当没写");
        assert_eq!(cs[1].answer, "二");
        let fixed = cs[1].with_id(body, "zz99").unwrap();
        assert_eq!(fixed, "甲::一 ^k1\n\n乙::二 ^zz99\n\n丙::三");
        assert_eq!(cs[2].with_id(body, "ab").unwrap(), format!("{body} ^ab"));
        assert_eq!(cards("标题", &fixed)[1].key, "zz99");
        // 改了别的段，没 id 的卡键不变；改了它自己，键就变。
        assert_eq!(cards("标题", "改了::别处\n\n丙::三")[1].key, cs[2].key);
        assert_ne!(cards("标题", "甲::一 ^k1\n\n丙::三改")[1].key, cs[2].key);
    }

    #[test]
    fn whole_note_fallback() {
        let cs = cards("光合作用", "植物把光变成糖。\n\n第二段。");
        assert_eq!(cs.len(), 1);
        assert_eq!((cs[0].key.as_str(), cs[0].question.as_str(), cs[0].answer.as_str()), ("", "光合作用", "植物把光变成糖。\n\n第二段。"));
        assert_eq!(cs[0].tail, None);
    }

    #[test]
    fn fresh_ids_skip_used() {
        let mut n = [0u64, 0, 1].into_iter();
        assert_eq!(fresh_id("x ^0000", || n.next().unwrap()), "1000");
    }
}
