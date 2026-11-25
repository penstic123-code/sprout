//! 把一张卡切成块：标题一块，之后每个空行隔开的段落一块。向量按块算，块的键就是内容哈希的前 32 位，
//! 所以在段落中间插一段，后面的块键不变，不会重算；同一张卡里两段一样的文字只算一块。

use std::collections::HashSet;

use kb_domain::Node;

pub struct Block {
    /// 内容哈希的前 32 位，存库和索引里的"块序号"就是它。
    pub key: u32,
    pub title: bool,
    pub text: String,
    pub hash: String,
}

pub fn split(node: &Node) -> Vec<Block> {
    let title = node.title.trim();
    // 先统一换行再按空行切：Windows 上写出的笔记是 CRLF，只找 LF 空行会整篇当成一段。
    let body = node.body.replace("\r\n", "\n");
    let paras = body.split("\n\n").map(str::trim).filter(|p| !p.is_empty());
    let mut seen = HashSet::new();
    std::iter::once((true, title))
        .chain(paras.map(|p| (false, p)))
        .filter(|(_, t)| !t.is_empty())
        .map(|(title, text)| {
            let h = hash(text);
            Block { key: (h >> 32) as u32, title, text: text.to_string(), hash: format!("{h:016x}") }
        })
        .filter(|b| seen.insert(b.key))
        .collect()
}

/// FNV-1a 64 位。不用标准库的 DefaultHasher：它的结果不保证跨 Rust 版本一致，会让存下的哈希全部失效。
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}
