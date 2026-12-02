//! 自动链接和反链（design/data.md「自动链接和反链」）：卡片的标题和别名就是关键词，别的卡正文里写到了就算"提到"，
//! 不用写 `[[ ]]`、不用画线。这里只有规则：从快照算出"谁提到了谁"，和一段行内片段里哪几截是关键词。
//! 派生数据，不写进 Markdown、不进 SQLite：每份快照在后台重算（kb-scene cull.rs 的重建里），标题集合没变就沿用自动机。
//!
//! 匹配规则在 title_link.rs（最左最长、ASCII 词边界和大小写、长度门槛、同名不链、不链自己）；这里再加两条：
//! - 只在正文字里找：代码块、行内代码、公式、已有的双链和网址、HTML 原文里都不找（块和片段的标记来自 markdown.rs）；
//! - 太常见的不链：被多于 `LinkRule::common` 张卡提到的关键词当普通词（比如一张叫"今天"的卡），卡面上不画、反链里不列。

use std::{collections::{HashMap, HashSet, hash_map::DefaultHasher}, hash::{Hash, Hasher}, ops::Range, sync::Arc};

use crate::{
    Id, Snapshot,
    markdown::{self, Block, Kind, Mark, Run},
    title_link::{LinkRule, TitleLinks},
};

#[derive(Default)]
pub struct Mentions {
    titles: Arc<TitleLinks>,
    /// 太常见、不链的卡（`TitleLinks::card` 的序号）。
    common: HashSet<u32>,
    /// 目标 → 提到它的卡（按标题排，同名按 id）。
    back: HashMap<Id, Vec<Id>>,
    /// 每张卡正文里提到的卡序号（去重排序）和那份正文的哈希：只挪了位置、正文没动的卡，下一份快照直接沿用，不再解析 Markdown 和跑自动机。
    per_card: HashMap<Id, (u64, Vec<u32>)>,
}

impl Mentions {
    /// 从快照算一遍。prev 是上一份：标题集合没变就沿用它的自动机（正文变了反链照样重算）。
    pub fn build(snap: &Snapshot, rule: &LinkRule, prev: Option<&Mentions>) -> Self {
        let live = || snap.nodes.values().filter(|n| !n.status.retired());
        let titles = TitleLinks::refresh(snap.nodes.values(), rule, prev.map(|p| &p.titles));
        let mut seen: HashMap<u32, Vec<Id>> = HashMap::new();
        let mut per_card = HashMap::new();
        if !titles.is_empty() {
            // 自动机是同一份（标题没变）才能沿用上一份的逐卡结果；换了自动机序号就不通用。
            let old = prev.filter(|p| Arc::ptr_eq(&p.titles, &titles)).map(|p| &p.per_card);
            for n in live() {
                let mut h = DefaultHasher::new();
                n.body.hash(&mut h);
                let print = h.finish();
                let cards = match old.and_then(|o| o.get(&n.id)) {
                    Some((p, cards)) if *p == print => cards.clone(),
                    _ => {
                        let mut cards: Vec<u32> = markdown::parse(&n.body).iter().filter(|b| linkable(&b.kind)).flat_map(|b| raw(&titles, &b.runs, Some(n.id))).map(|(_, c)| c).collect();
                        cards.sort_unstable();
                        cards.dedup();
                        cards
                    }
                };
                for &c in &cards {
                    seen.entry(c).or_default().push(n.id);
                }
                per_card.insert(n.id, (print, cards));
            }
        }
        let common: HashSet<u32> = seen.iter().filter(|(_, from)| from.len() > rule.common).map(|(c, _)| *c).collect();
        let title = |id: &Id| snap.nodes.get(id).map(|n| n.title.as_str()).unwrap_or("");
        let back = seen
            .into_iter()
            .filter(|(c, _)| !common.contains(c))
            .map(|(c, mut from)| {
                from.sort_by(|a, b| title(a).cmp(title(b)).then(a.cmp(b)));
                (titles.card(c), from)
            })
            .collect();
        Self { titles, common, back, per_card }
    }

    /// 自动机（聊天栏的标题链接也用这一份，不各建一个）。
    pub fn titles(&self) -> &Arc<TitleLinks> {
        &self.titles
    }

    /// 提到 target 的卡（不含它自己）。
    pub fn of(&self, target: Id) -> &[Id] {
        self.back.get(&target).map_or(&[], Vec::as_slice)
    }

    /// 一块正文里的关键词：（在 `runs` 拼起来的那段字里的字节范围，卡片）。不能链的块（代码、表格、图片）是空的。
    pub fn in_block(&self, b: &Block, skip: Option<Id>) -> Vec<(Range<usize>, Id)> {
        if linkable(&b.kind) { self.in_runs(&b.runs, skip) } else { Vec::new() }
    }

    /// 一串行内片段里的关键词：只在普通字（含加粗、斜体、删除线）里找；范围按片段拼起来的字算。skip 是这段字所属的卡。
    pub fn in_runs(&self, runs: &[Run], skip: Option<Id>) -> Vec<(Range<usize>, Id)> {
        raw(&self.titles, runs, skip).into_iter().filter(|(_, c)| !self.common.contains(c)).map(|(r, c)| (r, self.titles.card(c))).collect()
    }
}

/// 哪种块里找关键词：代码块、表格（原文是管道符）、图片、分隔线不找。
fn linkable(k: &Kind) -> bool {
    matches!(k, Kind::Para | Kind::Heading(_) | Kind::Item { .. } | Kind::Quote)
}

/// 普通字的片段才找；相邻的普通字片段连成一截再找（`**知识**图谱` 这种跨标记的也认）。
fn raw(titles: &TitleLinks, runs: &[Run], skip: Option<Id>) -> Vec<(Range<usize>, u32)> {
    let plain = |m: &Mark| matches!(m, Mark::Plain | Mark::Emph | Mark::Strong | Mark::StrongEmph | Mark::Strike);
    let mut out = Vec::new();
    let (mut at, mut seg, mut seg_at) = (0, String::new(), 0);
    let flush = |seg: &mut String, seg_at: usize, out: &mut Vec<(Range<usize>, u32)>| {
        out.extend(titles.find(seg, skip).into_iter().map(|l| (seg_at + l.start..seg_at + l.end, l.card)));
        seg.clear();
    };
    for r in runs {
        if plain(&r.mark) {
            if seg.is_empty() {
                seg_at = at;
            }
            seg.push_str(&r.text);
        } else if !seg.is_empty() {
            flush(&mut seg, seg_at, &mut out);
        }
        at += r.text.len();
    }
    if !seg.is_empty() {
        flush(&mut seg, seg_at, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::{Node, Status};

    fn node(n: u128, title: &str, body: &str) -> Node {
        Node { id: Id(n), kind: "note".into(), status: Status::Draft, title: title.into(), body: body.into(), aliases: Vec::new() }
    }

    fn snap(nodes: Vec<Node>) -> Snapshot {
        Snapshot { nodes: nodes.into_iter().map(|n| (n.id, n)).collect(), ..Snapshot::default() }
    }

    const RULE: LinkRule = LinkRule { min_chars: 2, min_latin: 3, common: 2 };

    /// 代码、双链、网址里不找；跨加粗的认；太常见的不链也不进反链；空标题不是关键词。
    #[test]
    fn mention_rules() {
        let s = snap(vec![
            node(1, "知识图谱", ""),
            node(2, "今天", ""),
            node(3, "", ""),
            node(10, "甲", "读了**知识**图谱。`知识图谱` [[知识图谱]] [知识图谱](http://x)\n\n```\n知识图谱\n```\n今天"),
            node(11, "乙", "今天"),
            node(12, "丙", "今天也是"),
        ]);
        let m = Mentions::build(&s, &RULE, None);
        assert_eq!(m.of(Id(1)), [Id(10)]);
        assert!(m.of(Id(2)).is_empty(), "三张卡提到「今天」，超过 common = 2，当普通词");
        let blocks = markdown::parse(&s.nodes[&Id(10)].body);
        let found: Vec<_> = blocks.iter().flat_map(|b| m.in_block(b, Some(Id(10)))).collect();
        assert_eq!(found, [(6..18, Id(1))], "只认正文里那一处（跨加粗），代码、双链、网址、代码块不认，「今天」太常见");
        // 标题没变：沿用自动机。
        let again = Mentions::build(&s, &RULE, Some(&m));
        assert!(Arc::ptr_eq(again.titles(), m.titles()));
    }

    /// 一万张卡、每张一段正文：整份重算（后台线程上）多久。debug 构建下量，只报不卡。
    #[test]
    fn ten_thousand_cards() {
        let nodes: Vec<Node> = (0..10_000u128).map(|i| node(i, &format!("卡片主题{i}号笔记"), &format!("今天整理了卡片主题{}号笔记，顺便读了 Rust 的所有权。", (i * 7) % 10_000))).collect();
        let s = snap(nodes);
        let t = Instant::now();
        let m = Mentions::build(&s, &LinkRule { common: 30, ..RULE }, None);
        eprintln!("一万张卡建反链：{:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        let again = Mentions::build(&s, &LinkRule { common: 30, ..RULE }, Some(&m));
        eprintln!("标题没变再算：{:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        assert_eq!(again.of(Id(7)).len(), 1);
    }
}
