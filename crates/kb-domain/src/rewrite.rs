//! 编辑页写回的落点（design/editor.md「写回对不上时」）：编辑中正文可能在别处被改（AI 整理、改名改链接、别的编辑器），
//! 两头各按一条规则找"这几块现在在哪"，改动永远不丢。
//! - 界面跟上新正文（`locate`）：前面、这段、后面三段比，前面变了就整段平移；
//! - 命令线程落笔（`splice`）：原处还是旧字就换原处，否则找旧字整块出现、离原处最近的地方；真找不到就把新字当新块接在正文末尾，两边的字都留着。

use std::ops::Range;

/// 旧正文 was 里 base 这段，在新正文 body 里到哪儿了。cands：这段此刻可能是什么（先放写回过的，再放原来的）。
/// 返回（第几个候选，它在新正文里的起点）。先比三段（前面、这段、后面都在），再比两段（前面变了：这段 + 后面还在结尾；
/// 后面变了：前面 + 这段还在开头），最后找候选整块出现、离原处最近的位置；都找不到是 None（这几块本身在别处被改了）。
pub fn locate(was: &str, base: Range<usize>, cands: &[&str], body: &str) -> Option<(usize, usize)> {
    let (pre, post) = (&was[..base.start], &was[base.end..]);
    let at_head = |x: &str| body.starts_with(pre) && body[pre.len()..].starts_with(x);
    let at_tail = |x: &str| body.len() >= x.len() + post.len() && body.ends_with(post) && body[..body.len() - post.len()].ends_with(x);
    let found = |k: usize| (k, pre.len());
    if let Some(k) = cands.iter().position(|x| at_head(x) && body.len() == pre.len() + x.len() + post.len() && body.ends_with(post)) {
        return Some(found(k));
    }
    for (k, x) in cands.iter().enumerate() {
        if at_tail(x) {
            return Some((k, body.len() - post.len() - x.len()));
        }
        if at_head(x) {
            return Some(found(k));
        }
    }
    cands.iter().enumerate().filter(|(_, x)| !x.trim().is_empty()).find_map(|(k, x)| nearest(body, x, base.start).map(|i| (k, i)))
}

/// 命令线程写回：body 里 range 这段应当是 old，换成 new。规则见文件头；old 是空的（末尾新接的段落）就接在正文结尾。
pub fn splice(body: &str, range: Range<usize>, old: &str, new: &str) -> String {
    let at = if old.is_empty() {
        None
    } else if body.get(range.clone()) == Some(old) {
        Some(range.start)
    } else {
        nearest(body, old, range.start)
    };
    let mut out = body.to_string();
    match at {
        Some(i) => out.replace_range(i..i + old.len(), new),
        None => {
            // 接在正文末尾：和前面的字空一行（新字自带的前导空白不要），正文结尾原来的空白留在最后。
            let end = body.trim_end().len();
            let new = new.trim_start();
            let lead = if end > 0 { "\n\n" } else { "" };
            out.insert_str(end, &format!("{lead}{new}"));
        }
    }
    out
}

/// 整块文字框里改完的正文 now 相对开始时的 was，折成一段 Rewrite（范围、旧字、新字）：只含改动所在的整行，
/// 这样编辑期间别处（AI）改了同一张卡的其他行，写回时旧字仍整块找得到，两边的改动都在。没改是 None；
/// 只是在行间插空行之类的（旧字全是空白，splice 无处定位）退回整段。
pub fn changed(was: &str, now: &str) -> Option<(Range<usize>, String, String)> {
    if was == now {
        return None;
    }
    let ok = |s: &str, i: usize| s.is_char_boundary(i);
    let mut p = was.bytes().zip(now.bytes()).take_while(|(a, b)| a == b).count();
    while !ok(was, p) || !ok(now, p) {
        p -= 1;
    }
    let mut s = was.bytes().rev().zip(now.bytes().rev()).take_while(|(a, b)| a == b).count().min(was.len() - p).min(now.len() - p);
    while !ok(was, was.len() - s) || !ok(now, now.len() - s) {
        s -= 1;
    }
    let start = was[..p].rfind('\n').map_or(0, |i| i + 1);
    let tail = &was[was.len() - s..];
    let keep = tail.find('\n').unwrap_or(tail.len());
    let (end_was, end_now) = (was.len() - s + keep, now.len() - s + keep);
    let old = &was[start..end_was];
    if old.trim().is_empty() {
        return Some((0..was.len(), was.to_string(), now.to_string()));
    }
    Some((start..end_was, old.to_string(), now[start..end_now].to_string()))
}

/// x 在 body 里整块出现、离 near 最近的位置：x 的字（去掉前导空白）前面到行首只有空白、后面到行尾只有空白，不会落在别的字中间。
fn nearest(body: &str, x: &str, near: usize) -> Option<usize> {
    let lead = x.len() - x.trim_start().len();
    let whole = |i: usize| {
        let (pre, post) = (&body[..i + lead], &body[i + x.len()..]);
        let line = pre.rfind('\n').map_or(0, |n| n + 1);
        pre[line..].trim().is_empty() && post[..post.find('\n').unwrap_or(post.len())].trim().is_empty()
    };
    body.match_indices(x).map(|(i, _)| i).filter(|&i| whole(i)).min_by_key(|&i| i.abs_diff(near))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 前面的正文变长了（AI 在前面加了一段）：这段平移过去，没写回的和写回过的都认得出来。
    #[test]
    fn shifts_when_text_before_changes() {
        let was = "# 题\n\n第一段\n\n我在改的\n\n尾巴";
        let base = was.find("我在改的").unwrap()..was.find("\n\n尾巴").unwrap();
        let body = "# 题\n\n前面加了一段\n\n第一段\n\n我在改的\n\n尾巴";
        assert_eq!(locate(was, base.clone(), &["我在改的"], body), Some((0, body.find("我在改的").unwrap())));
        // 写回过（库里是"我在改的字"）、前面也变了：认出是自己写的那份。
        let body2 = "前面\n\n第一段\n\n我在改的字\n\n尾巴";
        assert_eq!(locate(was, base.clone(), &["我在改的字", "我在改的"], body2), Some((0, body2.find("我在改的字").unwrap())));
        // 写回内容恰好是原文的前缀（"我在改"）也不会认错：原文还在，就是还没写进去。
        assert_eq!(locate(was, base.clone(), &["我在改", "我在改的"], was), Some((1, base.start)));
        // 这段本身被别处改了：找不到，不猜。
        assert_eq!(locate(was, base, &["我在改的"], "# 题\n\n第一段\n\n整理过的\n\n尾巴"), None);
    }

    /// 命令线程落笔：原处、整块出现的最近处、找不到时接在末尾；旧字只是别的字的一部分时不换。
    #[test]
    fn splice_never_drops_the_edit() {
        let body = "a\n\n- x\n\nb\n";
        assert_eq!(splice(body, 3..6, "- x", "- y"), "a\n\n- y\n\nb\n");
        // 前面多了字，range 过时：按旧字找到它。
        let moved = format!("新的\n\n{body}");
        assert_eq!(splice(&moved, 3..6, "- x", "- y"), "新的\n\na\n\n- y\n\nb\n");
        // 旧字只出现在别的字中间（"- xy"）：不换那里，新字接在末尾。
        assert_eq!(splice("a\n\n- xy\n", 0..3, "- x", "- y"), "a\n\n- xy\n\n- y\n");
        // 末尾新接的段落（old 是空的）。
        assert_eq!(splice("a\n", 1..1, "", "\n\n新段"), "a\n\n新段\n");
        assert_eq!(splice("", 0..0, "", "新段"), "新段");
    }

    /// 整框改完折成一段：只含改动的整行；两边各改不同行，写回后都在。
    #[test]
    fn changed_keeps_other_lines_out_of_the_range() {
        let was = "一\n二\n三\n";
        let now = "一\n二改\n三\n";
        let (r, old, new) = changed(was, now).unwrap();
        assert_eq!((old.as_str(), new.as_str()), ("二", "二改"));
        // 编辑期间 AI 改了第三行：库里是新的，写回仍只换第二行。
        assert_eq!(splice("一\n二\n三（AI）\n", r, &old, &new), "一\n二改\n三（AI）\n");
        assert!(changed(was, was).is_none());
        // 末尾接新行、空正文起笔。
        let (r, old, new) = changed("一\n", "一\n新\n").unwrap();
        assert_eq!(splice("一\n", r, &old, &new), "一\n新\n");
        let (r, old, new) = changed("", "新").unwrap();
        assert_eq!(splice("", r, &old, &new), "新");
    }
}
