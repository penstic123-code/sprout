//! 把一张卡切成块：第 0 块是标题，之后每个空行隔开的段落一块。向量按块算，按块的内容哈希判断变没变。

use kb_domain::Node;

pub struct Block {
    pub index: u32,
    pub text: String,
    pub hash: String,
}

pub fn split(node: &Node) -> Vec<Block> {
    let title = node.title.trim();
    let paras = node.body.split("\n\n").map(str::trim).filter(|p| !p.is_empty());
    std::iter::once(title)
        .filter(|t| !t.is_empty())
        .map(|t| (0, t))
        .chain(paras.enumerate().map(|(i, p)| (i as u32 + 1, p)))
        .map(|(index, text)| Block { index, text: text.to_string(), hash: hash(text) })
        .collect()
}

/// FNV-1a 64 位。不用标准库的 DefaultHasher：它的结果不保证跨 Rust 版本一致，会让存下的哈希全部失效。
fn hash(s: &str) -> String {
    let h = s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{h:016x}")
}
