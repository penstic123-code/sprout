//! 正文里的双链 `[[标题]]`（plan.md 3.2）：找出来、改名时改写。纯文本规则。
//! `[[标题|别名]]`、`[[标题#小节]]` 的目标只取标题；代码围栏和行内代码里的不算。

use std::ops::Range;

/// 每个双链目标的字节范围。
pub fn targets(body: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut fenced = false;
    let mut at = 0;
    for line in body.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
        } else if !fenced {
            scan_line(line, at, &mut out);
        }
        at += line.len();
    }
    out
}

fn scan_line(line: &str, base: usize, out: &mut Vec<Range<usize>>) {
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        if rest.starts_with('`') {
            // 行内代码：跳到下一个反引号；没有配对就当普通字符。
            i += rest[1..].find('`').map_or(1, |n| n + 2);
        } else if let Some(inner) = rest.strip_prefix("[[").and_then(|r| r.split_once("]]")) {
            let inner = inner.0;
            let len = inner.find(['|', '#']).unwrap_or(inner.len());
            if len > 0 {
                out.push(base + i + 2..base + i + 2 + len);
            }
            i += inner.len() + 4;
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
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
