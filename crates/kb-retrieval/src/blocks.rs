//! 把一张卡切成块：标题一块，正文按 Markdown 块（kb_domain::markdown）切，中间没隔空行的相邻块并成一段
//! （标题紧跟正文、一串列表项这样写在一起的算一段），每段取原文。向量按段算，段的键就是内容哈希的前 32 位，
//! 所以在段落中间插一段，后面的段键不变，不会重算；同一张卡里两段一样的文字只算一段。
//! 卡引用的附件取出的文字（design/inbox.md 5.6）另切（`attached`）：每页按行攒成不超过 `chunk` 字的块，块记着自己是哪个文件的第几页。
//! 附件的块只在那张卡的附件文字变了时切一次，由后台线程按卡缓存（worker.rs）；正文每次现切（便宜）。

use std::collections::HashSet;

use kb_domain::{
    extract::{Attachment, FilePage},
    fnv64, markdown, Node,
};

pub struct Block {
    /// 内容哈希的前 32 位，存库和索引里的"块序号"就是它。
    pub key: u32,
    pub title: bool,
    /// 附件文字里的块：哪个文件的第几页；卡自己的标题和正文是 None。
    pub page: Option<FilePage>,
    pub text: String,
    pub hash: String,
}

/// 卡的标题和正文的块，同一张卡里重复的段只留一个。
pub fn split(node: &Node) -> Vec<Block> {
    let body = &node.body;
    // 空行块只是留白，不进检索的段。
    let blocks: Vec<_> = markdown::parse(body).into_iter().filter(|b| !matches!(b.kind, markdown::Kind::Gap { .. })).collect();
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
        .map(|(title, text)| block(title, None, text))
        .filter(|b| seen.insert(b.key))
        .collect()
}

/// 一张卡引用的附件的块：`chunk` 是一块最多多少字（行不拆，一行就超过的单独成块）。重复的块只留一个。
pub fn attached(files: &[Attachment], chunk: usize) -> Vec<Block> {
    let mut seen = HashSet::new();
    files
        .iter()
        .flat_map(|a| a.pages.iter().enumerate().map(move |(i, text)| (FilePage { file: a.file.clone(), page: i as u32 }, text)))
        .flat_map(|(at, text)| chunks(text, chunk).into_iter().map(move |c| block(false, Some(at.clone()), c)))
        .filter(|b| seen.insert(b.key))
        .collect()
}

fn block(title: bool, page: Option<FilePage>, text: String) -> Block {
    let h = fnv64(&text);
    Block { key: (h >> 32) as u32, title, page, text, hash: format!("{h:016x}") }
}

/// 一页的文字按行攒块：加上下一行会超过 `max` 字就另起一块。
fn chunks(text: &str, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        match out.last_mut() {
            Some(last) if last.chars().count() + line.chars().count() < max => {
                last.push('\n');
                last.push_str(line);
            }
            _ => out.push(line.to_string()),
        }
    }
    out
}
