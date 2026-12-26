//! 标题自动链接的匹配规则（design/chat-ai.md「标题自动链接」）：一段文字里出现已有卡片的标题
//! 或 frontmatter `aliases` 同义词，就报出位置和卡片。纯规则，不画东西，不用 AI。
//!
//! 一个 Aho-Corasick 自动机装下所有标题和别名，匹配一段文字只走一遍；
//! 快照里标题集合没变就不重建（`fingerprint`）。规则：
//! - 取最左、最长的匹配，匹配之间不重叠；
//! - 中文没有词边界，按字匹配；标题全是 ASCII 字母数字的，前后必须不是字母数字（不在单词中间链）；
//! - 太短的不链（到处都是）：含中文等非 ASCII 字的短于 `min_chars` 个字，纯 ASCII 的短于 `min_latin` 个字母；
//!   空标题自然不够长，永远不是关键词；已被合并 / 取代的卡不链；
//! - 同一个字符串属于多张卡就不链（和双链"同名不解析"同一条规矩）；
//! - 不给卡片自己链自己（`skip`）；
//! - 全角 / 半角的标点字母当同一个字、空白不算（`fold`）：AI 写「德语重音: 前缀决定」也认得出标题「德语重音：前缀决定」，
//!   不至于只剩短标题「德语」被链上。标题和文字都折一遍再匹配，位置换回原文。

use std::{
    borrow::Cow,
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    sync::Arc,
};

use aho_corasick::{AhoCorasick, MatchKind};

use crate::{Id, Node};

/// 关键词的长度门槛（设置 `[link]`，kb-app 读 `assets/link/defaults.toml` 叠知识库 settings.toml）；
/// common 不在这里用，是 mention.rs 的"太常见"门槛，放一处好一起传。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LinkRule {
    /// 含非 ASCII 字（中文）的关键词至少几个字。
    pub min_chars: usize,
    /// 纯 ASCII 的关键词至少几个字符：两个字母的缩写在英文里太多歧义。
    pub min_latin: usize,
    /// 被多于这么多张卡提到的关键词当普通词，不链（mention.rs）。
    pub common: usize,
}

impl LinkRule {
    /// 这个词够不够长：中文按字，纯 ASCII 按字符。
    fn long_enough(&self, t: &str) -> bool {
        let n = t.chars().count();
        n >= if t.is_ascii() { self.min_latin } else { self.min_chars }.max(1)
    }
}

/// 文字里的一处链接：字节范围和指向的卡片在 `TitleLinks::card` 里的序号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub start: usize,
    pub end: usize,
    pub card: u32,
}

#[derive(Default)]
pub struct TitleLinks {
    ac: Option<AhoCorasick>,
    /// 每个模式属于哪张卡（`cards` 的序号）。
    owner: Vec<u32>,
    cards: Vec<Id>,
    /// 这个模式全是 ASCII 字母数字（要查前后边界）。
    word: Vec<bool>,
    print: u64,
}

impl TitleLinks {
    /// 标题集合的指纹：id、标题、别名、状态是否退役、长度门槛任一变了就变。
    /// 快照每次改动（拖一下卡片）版本都变，但标题没变时不该重建自动机。
    pub fn fingerprint<'a>(nodes: impl Iterator<Item = &'a Node>, rule: &LinkRule) -> u64 {
        // 求和而不是顺序哈希：HashMap 的遍历顺序不固定。
        let sum = nodes
            .map(|n| {
                let mut h = DefaultHasher::new();
                (n.id, &n.title, &n.aliases, n.status.retired()).hash(&mut h);
                h.finish()
            })
            .fold(0u64, u64::wrapping_add);
        let mut h = DefaultHasher::new();
        (rule.min_chars, rule.min_latin).hash(&mut h);
        sum ^ h.finish()
    }

    pub fn build<'a>(nodes: impl Iterator<Item = &'a Node> + Clone, rule: &LinkRule) -> Self {
        let print = Self::fingerprint(nodes.clone(), rule);
        // 字符串 → 卡片；同一个字符串属于不同的卡就记成 None（不链）。
        let mut by_text: HashMap<String, Option<Id>> = HashMap::new();
        for n in nodes.filter(|n| !n.status.retired()) {
            for t in std::iter::once(&n.title).chain(&n.aliases) {
                let t = fold(t).0;
                if !rule.long_enough(&t) {
                    continue;
                }
                by_text.entry(t.to_ascii_lowercase()).and_modify(|o| *o = o.filter(|id| *id == n.id)).or_insert(Some(n.id));
            }
        }
        let mut texts: Vec<(String, Id)> = by_text.into_iter().filter_map(|(t, id)| id.map(|id| (t, id))).collect();
        texts.sort(); // 自动机的构造和模式序号不依赖 HashMap 的顺序
        let mut cards: Vec<Id> = Vec::new();
        let mut index: HashMap<Id, u32> = HashMap::new();
        let owner = texts.iter().map(|(_, id)| *index.entry(*id).or_insert_with(|| { cards.push(*id); cards.len() as u32 - 1 })).collect();
        let word = texts.iter().map(|(t, _)| t.chars().all(|c| c.is_ascii_alphanumeric())).collect();
        let ac = (!texts.is_empty()).then(|| AhoCorasick::builder().match_kind(MatchKind::LeftmostLongest).ascii_case_insensitive(true).build(texts.iter().map(|(t, _)| t)).expect("模式是普通字符串，自动机必能建"));
        Self { ac, owner, cards, word, print }
    }

    /// 标题集合没变（指纹相同）就沿用上一份，变了才重建：白板的缓存（mention.rs）和聊天栏（kb-app chat/links.rs）都从这一处取，各自不重写这一步。
    pub fn refresh<'a>(nodes: impl Iterator<Item = &'a Node> + Clone, rule: &LinkRule, prev: Option<&Arc<Self>>) -> Arc<Self> {
        match prev {
            Some(p) if Self::fingerprint(nodes.clone(), rule) == p.print => p.clone(),
            _ => Arc::new(Self::build(nodes, rule)),
        }
    }

    pub fn print(&self) -> u64 {
        self.print
    }

    pub fn card(&self, i: u32) -> Id {
        self.cards[i as usize]
    }

    /// 模式条数（标题加别名，去掉重复和不链的）。
    pub fn len(&self) -> usize {
        self.owner.len()
    }

    pub fn is_empty(&self) -> bool {
        self.owner.is_empty()
    }

    /// 一段文字里所有链接，按位置排。`skip` 是文字所属的卡片（不链自己）。
    /// 大小写：自动机对 ASCII 不分大小写；中文本来没有大小写。
    pub fn find(&self, text: &str, skip: Option<Id>) -> Vec<Link> {
        let Some(ac) = &self.ac else { return Vec::new() };
        let alnum_at = |i: usize, before: bool| {
            let c = if before { text[..i].chars().next_back() } else { text[i..].chars().next() };
            c.is_some_and(|c| c.is_ascii_alphanumeric())
        };
        let (folded, back) = fold(text);
        ac.find_iter(folded.as_ref())
            .filter_map(|m| {
                // 折过的位置换回原文：起点是第一个字的起点，终点是最后一个字的终点（折掉的空白不算进链接）。
                let (start, end) = match &back {
                    Some(b) => (b[m.start()].0, b[m.end() - 1].1),
                    None => (m.start(), m.end()),
                };
                let p = m.pattern().as_usize();
                let card = self.owner[p];
                let ok = skip != Some(self.cards[card as usize]) && !(self.word[p] && (alnum_at(start, true) || alnum_at(end, false)));
                ok.then_some(Link { start, end, card })
            })
            .collect()
    }
}

/// 匹配前折一遍：全角的 ASCII 字（U+FF01 到 U+FF5E：「：」「，」「（」「Ａ」……）换成半角，空白（含全角空格）去掉。
/// 返回折过的文字，和它每个字节来自原文哪个字（起、止字节）；什么都不用折（多数正文）就不建这张表，原样用。
fn fold(text: &str) -> (Cow<'_, str>, Option<Vec<(usize, usize)>>) {
    let wide = |c: char| ('\u{FF01}'..='\u{FF5E}').contains(&c);
    if !text.chars().any(|c| c.is_whitespace() || wide(c)) {
        return (Cow::Borrowed(text), None);
    }
    let (mut out, mut back) = (String::with_capacity(text.len()), Vec::with_capacity(text.len()));
    for (i, c) in text.char_indices().filter(|(_, c)| !c.is_whitespace()) {
        let src = (i, i + c.len_utf8());
        let c = if wide(c) { char::from_u32(c as u32 - 0xFEE0).unwrap_or(c) } else { c };
        out.push(c);
        back.extend(std::iter::repeat_n(src, c.len_utf8()));
    }
    (Cow::Owned(out), Some(back))
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::Status;

    fn node(n: u128, title: &str, aliases: &[&str]) -> Node {
        Node { id: Id(n), kind: "note".into(), status: Status::Draft, title: title.into(), body: String::new(), aliases: aliases.iter().map(|a| a.to_string()).collect() }
    }

    fn found<'a>(l: &TitleLinks, text: &'a str, skip: Option<Id>) -> Vec<(&'a str, Id)> {
        l.find(text, skip).iter().map(|k| (&text[k.start..k.end], l.card(k.card))).collect()
    }

    const RULE: LinkRule = LinkRule { min_chars: 2, min_latin: 2, common: usize::MAX };

    #[test]
    fn matching_rules() {
        let nodes = [node(1, "知识图谱", &["KG"]), node(2, "图谱", &[]), node(3, "Rust", &["锈语言"]), node(4, "我", &[])];
        let l = TitleLinks::build(nodes.iter(), &RULE);
        // 最长优先：「知识图谱」不被「图谱」抢走；别名也认；一个字的标题不链。
        assert_eq!(found(&l, "我想学知识图谱，也想看图谱和锈语言", None), [("知识图谱", Id(1)), ("图谱", Id(2)), ("锈语言", Id(3))]);
        // 别名 KG 是 ASCII：夹在字母里不链，独立出现才链（不分大小写），中文紧挨着算边界。
        assert_eq!(found(&l, "KGB 和 okg 不链，kg 和中文kg链", None), [("kg", Id(1)), ("kg", Id(1))]);
        assert_eq!(found(&l, "用Rust写", None), [("Rust", Id(3))]);
        assert!(found(&l, "Rusty rust2", None).is_empty());
        // 不链自己。
        assert_eq!(found(&l, "知识图谱和图谱", Some(Id(1))), [("图谱", Id(2))]);
        // 同一个字符串属于两张卡：都不链；退役的卡不链。
        let mut dup = nodes.to_vec();
        dup.push(node(5, "图谱", &[]));
        dup.push(Node { status: Status::Merged { into: Id(1) }, ..node(6, "旧卡片", &[]) });
        let l = TitleLinks::build(dup.iter(), &RULE);
        assert_eq!(found(&l, "图谱 旧卡片 知识图谱", None), [("知识图谱", Id(1))]);
        // 纯 ASCII 另有门槛：min_latin 3 时两个字母的别名 KG 不链，中文两个字照链。
        let l = TitleLinks::build(nodes.iter(), &LinkRule { min_latin: 3, ..RULE });
        assert_eq!(found(&l, "kg 和图谱", None), [("图谱", Id(2))]);
    }

    /// 全角半角标点、空白不同也认得出长标题（修：AI 写「德语重音: 前缀决定」时只链上了短标题「德语」）。
    #[test]
    fn folds_width_and_spaces() {
        let nodes = [node(1, "德语", &[]), node(2, "德语重音：前缀决定", &[])];
        let l = TitleLinks::build(nodes.iter(), &RULE);
        assert_eq!(found(&l, "看德语重音: 前缀决定这张", None), [("德语重音: 前缀决定", Id(2))]);
        assert_eq!(found(&l, "德语重音：前缀决定和德语", None), [("德语重音：前缀决定", Id(2)), ("德语", Id(1))]);
    }

    /// 退出标准：一万个标题下匹配一段正文不超过 1 ms（这里在 debug 构建下量，发布版更快）。
    #[test]
    fn ten_thousand_titles_one_paragraph() {
        let nodes: Vec<Node> = (0..10_000u128).map(|i| node(i, &format!("卡片主题{i}号笔记"), &[])).collect();
        let l = TitleLinks::build(nodes.iter(), &RULE);
        let para = "今天整理了卡片主题42号笔记和卡片主题9999号笔记，顺便读了 Rust 的所有权，想起之前写的卡片主题7号笔记。".repeat(3);
        assert_eq!(l.find(&para, None).len(), 9);
        let t = Instant::now();
        for _ in 0..200 {
            std::hint::black_box(l.find(std::hint::black_box(&para), None));
        }
        let each = t.elapsed().as_secs_f64() * 1000.0 / 200.0;
        eprintln!("一万标题匹配一段（{} 字节）：{each:.4} ms", para.len());
        assert!(each < 1.0, "{each} ms");
    }
}
