//! 把一张卡切成块：标题一块，正文按 Markdown 块（kb_domain::markdown）切，中间没隔空行的相邻块并成一段
//! （标题紧跟正文、一串列表项这样写在一起的算一段），每段取原文。向量按段算，段的键就是内容哈希的前 32 位，
//! 所以在段落中间插一段，后面的段键不变，不会重算；同一张卡里两段一样的文字只算一段。

use std::collections::HashSet;

use kb_domain::{fnv64, markdown, Node};

pub struct Block {
    /// 内容哈希的前 32 位，存库和索引里的"块序号"就是它。
    pub key: u32,
    pub title: bool,
    pub text: String,
    pub hash: String,
}

pub fn split(node: &Node) -> Vec<Block> {
    let body = &node.body;
    let blocks = markdown::parse(body);
    // 每段的原文范围：从这段第一块的开头到最后一块的结尾。
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        match spans.last_mut() {
            Some(s) if !markdown::blank_between(body, &blocks[i - 1], b) => s.1 = b.src.end,
            _ => spans.push((b.src.start, b.src.end)),
        }
    }
    // 原文统一成 LF 再算哈希：同一篇笔记在 Windows 上存成 CRLF 也是同一段。
    let paras = spans.into_iter().map(|(a, b)| body[a..b].trim().replace("\r\n", "\n"));
    let mut seen = HashSet::new();
    std::iter::once((true, node.title.trim().to_string()))
        .chain(paras.map(|p| (false, p)))
        .filter(|(_, t)| !t.is_empty())
        .map(|(title, text)| {
            let h = fnv64(&text);
            Block { key: (h >> 32) as u32, title, text, hash: format!("{h:016x}") }
        })
        .filter(|b| seen.insert(b.key))
        .collect()
}

