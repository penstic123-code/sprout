//! "同一篇已经在库里"怎么认（design/inbox.md 5.4「重复导入」）。跳过等于不把来源里这一份收进来，所以认得要严：
//! 只有来源里的东西库里那张卡全都有，才算同一篇；拿不准就当新卡建（多一张能删，丢了找不回）。
//! - 标题相同，去掉链接后的正文相同（换行写法不算差别）；
//! - 链接指着同样的东西：附件按放进 files/ 后的名字（同内容才会同名，`Store::import_file`），笔记链接按目标的名字
//!   （本库改写过路径、重名加过数字后缀，这两样不比）；
//! - 来源写的属性和别名，库里那张卡都有（库里多出来的没关系：软件里后加的属性、导入来源记录）。

use std::collections::HashMap;

use kb_domain::{markdown, media, Id, Props, Snapshot};

use crate::links;

/// 主题卡的 kind（和 kb-command `TOPIC_KIND` 同一个词；kb-import 不依赖命令层，这里只比字符串）。
pub const TOPIC: &str = "topic";

/// 标题 → 库里这个标题的卡。主题卡不算：它们按文件夹另外认。只按标题建索引，正文到判重时才对同标题的几张现算。
pub struct Index(HashMap<String, Vec<Id>>);

impl Index {
    pub fn new(snap: &Snapshot) -> Index {
        let mut by: HashMap<String, Vec<Id>> = HashMap::new();
        for n in snap.nodes.values().filter(|n| !n.status.retired() && n.kind != TOPIC) {
            by.entry(n.title.clone()).or_default().push(n.id);
        }
        // 快照是散列表：排一下，同一个库每次认到的是同一张（最早的）。
        by.values_mut().for_each(|v| v.sort());
        Index(by)
    }

    pub fn titled(&self, title: &str) -> bool {
        self.0.contains_key(title)
    }

    /// 标题和去掉链接的正文都一样的几张：还要比链接和属性（`same`），比之前得先知道附件进 files/ 后叫什么。
    pub fn candidates(&self, snap: &Snapshot, title: &str, body: &str) -> Vec<Id> {
        let want = text(body);
        self.0.get(title).into_iter().flatten().copied().filter(|id| text(&snap.nodes[id].body) == want).collect()
    }
}

/// 去掉所有链接后的字。
fn text(body: &str) -> String {
    links::without_links(&body.replace("\r\n", "\n"))
}

/// 每个链接指着什么（排过序）。
fn targets(body: &str) -> Vec<String> {
    let files = format!("{}/", media::FILES_DIR);
    let mut out: Vec<String> = markdown::refs(body)
        .into_iter()
        .map(|r| {
            if !r.wiki && let Some(file) = media::path(&r.dest).filter(|p| p.starts_with(&files)) {
                return file;
            }
            note_name(&r.dest)
        })
        .collect();
    out.sort();
    out
}

/// 笔记链接的目标只比名字：不比路径、`#小节`、`.md` 和重名后缀（" 2"）。
fn note_name(dest: &str) -> String {
    let d = dest.split(['#', '|']).next().unwrap_or("");
    let d = d.rsplit(['/', '\\']).next().unwrap_or(d).trim();
    let d = d.strip_suffix(".md").unwrap_or(d);
    let base = d.rsplit_once(' ').filter(|(_, n)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())).map_or(d, |(b, _)| b);
    base.to_lowercase()
}

/// 库里的卡 `have` 是不是把来源这一份（改写过链接的 `body`、`props`、`aliases`）全装下了。
/// `skip_prop`：不参与比较的属性名（导回本软件导出的笔记时，它带着的来源记录改名后的那一行）。
pub fn same(snap: &Snapshot, have: Id, body: &str, props: &Props, aliases: &[String], skip_prop: &str) -> bool {
    let node = &snap.nodes[&have];
    if targets(&node.body) != targets(body) {
        return false;
    }
    let mine = snap.props.get(&have);
    let value = |s: &str| s.replace("\r\n", "\n").trim().to_string();
    props.iter().filter(|(k, _)| k != skip_prop).all(|(k, v)| mine.is_some_and(|m| m.iter().any(|(mk, mv)| mk == k && value(mv) == value(v)))) && aliases.iter().all(|a| node.aliases.contains(a))
}

#[cfg(test)]
mod tests {
    use super::{note_name, targets};

    #[test]
    fn link_targets_ignore_path_and_suffix_but_not_the_file() {
        assert_eq!(note_name("子/丙 2#节"), note_name("丙.md"));
        assert_ne!(targets("![](<../files/a.png>)"), targets("![](<../files/b.png>)"));
        assert_eq!(targets("[[丙 2|别名]]"), targets("[[子/丙|别名]]"));
    }
}
