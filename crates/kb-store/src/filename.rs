//! 笔记文件名 = 标题（plan.md 3.2）：换掉不能用的字符，重名加后缀。

use std::path::{Path, PathBuf};

use kb_domain::Id;

use crate::md;

const BAD: [(char, char); 9] = [('\\', '＼'), ('/', '／'), (':', '：'), ('*', '＊'), ('?', '？'), ('"', '＂'), ('<', '＜'), ('>', '＞'), ('|', '｜')];

pub fn sanitize(title: &str) -> String {
    let s: String = title.chars().map(|c| BAD.iter().find(|b| b.0 == c).map_or(c, |b| b.1)).collect();
    let s = s.trim().trim_end_matches('.');
    if s.is_empty() { "未命名".into() } else { s.into() }
}

/// 这篇笔记该写到哪：第一个"空着，或者里面已经是同一个 id"的 `标题.md`、`标题 2.md`……
/// 同一个 id 总是落在同一个位置，所以重做写入是幂等的。
/// `claim`：内容被它认可的文件也算空位（撤销收编留下的原文，重做时要写回同一个文件名）。
pub fn pick(dir: &Path, id: Id, title: &str, claim: impl Fn(&str) -> bool) -> PathBuf {
    let base = sanitize(title);
    (1..)
        .map(|n| dir.join(if n == 1 { format!("{base}.md") } else { format!("{base} {n}.md") }))
        .find(|p| match std::fs::read_to_string(p) {
            Err(_) => true,
            Ok(t) => md::parse(&t, "").is_ok_and(|n| n.node.id == id) || claim(&t),
        })
        .expect("无限序列")
}
