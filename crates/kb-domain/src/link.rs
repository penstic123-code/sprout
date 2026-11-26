//! 正文里的双链 `[[标题]]`（plan.md 3.2）：找出来、改名时改写。
//! 怎么认双链归 markdown.rs（`[[标题|别名]]`、`[[标题#小节]]` 只取标题；代码里的不算），这里只取范围、做替换。

use std::ops::Range;

use crate::markdown::{self, Mark};

/// 每个双链目标的字节范围，按出现顺序。
pub fn targets(body: &str) -> Vec<Range<usize>> {
    let mut out: Vec<_> = markdown::parse(body)
        .into_iter()
        .flat_map(|b| b.runs)
        .filter_map(|r| match r.mark {
            Mark::Wiki(range) => Some(range),
            _ => None,
        })
        .collect();
    out.dedup();
    out
}

/// 双链目标认哪篇（design/data.md）：先认文件名（`by_stem`），再认唯一的标题（`with_title` 是用了这个标题的全部笔记），都不行就不解析。
/// 存储解析双链和导出改写双链共用这一条。
pub fn resolve(by_stem: Option<crate::Id>, with_title: &[crate::Id]) -> Option<crate::Id> {
    by_stem.or(match with_title {
        [only] => Some(*only),
        _ => None,
    })
}

pub fn titles(body: &str) -> Vec<&str> {
    targets(body).into_iter().map(|r| &body[r]).collect()
}

/// 把指向 `old` 的双链改成指向 `new`。没有要改的返回 None。
pub fn rename(body: &str, old: &str, new: &str) -> Option<String> {
    let hits: Vec<_> = targets(body).into_iter().filter(|r| &body[r.clone()] == old).collect();
    if hits.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(body.len());
    let mut at = 0;
    for r in hits {
        out.push_str(&body[at..r.start]);
        out.push_str(new);
        at = r.end;
    }
    out.push_str(&body[at..]);
    Some(out)
}
