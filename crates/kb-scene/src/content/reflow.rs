//! 白板卡面的段落续行。只改展示用的 Run，笔记、编辑、复制和引用的原文都不改。

use kb_domain::markdown::{Mark, Run};

use crate::measure::{cjk, closing};

/// 粘贴、画卡和再次复制共用同一条规则。长段的开头只作检索标题，原文整段保留。
pub fn split_pasted_prose(text: &str) -> (&str, &str) {
    let text = text.trim();
    let (first, rest) = text.split_once('\n').map_or((text, None), |(f, r)| (f, Some(r)));
    let line = first.trim();
    let heading = line.trim_start_matches('#');
    let clean = if heading.len() < line.len() && heading.starts_with(char::is_whitespace) && !heading.trim().is_empty() {
        heading.trim()
    } else {
        line
    };
    let limit = match rest {
        Some(rest) if continues(first, rest.lines().next().unwrap_or_default()) => 36,
        Some(rest) if clean.chars().take(81).count() <= 80 => return (clean, rest.trim()),
        Some(_) => 80,
        None if clean.chars().take(61).count() <= 60 => return (clean, ""),
        None => 36,
    };
    let mut chars = clean.char_indices().peekable();
    for count in 1..=limit {
        let Some((idx, ch)) = chars.next() else { return (clean, text) };
        let end = matches!(ch, '。' | '！' | '？')
            || (matches!(ch, '.' | '!' | '?') && chars.peek().is_none_or(|&(_, next)| next.is_whitespace()));
        if end && count >= 4 { return (&clean[..idx + ch.len_utf8()], text); }
    }
    let end = chars.next().map_or(clean.len(), |(idx, _)| idx);
    (clean[..end].trim_end(), text)
}

/// 仅当标题与自动截取的开头完全一致、且该开头仍在正文里时省略。用户自拟标题照常保留。
pub fn pasted_title_repeats(title: &str, body: &str) -> bool {
    if title.is_empty() || !body.trim_start().starts_with(title) { return false; }
    let text = body.trim();
    let (lead, rest) = split_pasted_prose(text);
    lead == title && rest.len() == text.len()
}

/// 从 PDF 等复制的行尾经常落在一句话中间。仅接回像正文的续行，短行、句末、
/// Markdown 强制换行、标题、列表和缩进均保留。白板粘贴也据此避免把半句话拆成标题。
pub(super) fn continues(first: &str, second: &str) -> bool {
    let first = first.trim_end_matches('\r');
    let next = second.trim_end();
    if first.ends_with("  ") || first.ends_with('\\') || next.is_empty() || next.starts_with("  ") || next.starts_with(['\t', '　']) {
        return false;
    }
    let line = first.trim();
    let next = next.trim_start();
    let structural = |s: &str| {
        s.starts_with(['#', '>', '|', '•', '▪', '●', '—', '~']) || s.starts_with("- ") || s.starts_with("* ") ||
        s.starts_with("+ ") || s.starts_with("-- ") || s.starts_with('`') ||
        s.strip_prefix(|c: char| c.is_ascii_digit()).is_some_and(|s| {
            let tail = s.trim_start_matches(|c: char| c.is_ascii_digit());
            tail.starts_with(". ") || tail.starts_with(") ") || tail.starts_with('、')
        })
    };
    if line.is_empty() || structural(line) || structural(next) || line.ends_with(['。', '！', '？', '；', '：', '.', '!', '?', ';', ':', '…', '”', '」', '』']) {
        return false;
    }
    // 长行或语义明确的逗号续行。短标题、分行记事和诗句不靠一个换行就合并。
    line.ends_with(['，', '、', ',']) || line.chars().filter(|c| cjk(*c)).take(12).count() == 12 ||
        (line.split_whitespace().take(4).count() == 4 && next.starts_with(char::is_lowercase))
}

/// 中日文直接相接，英文单词之间留一个空格。用行内标记内侧的正文判断。
pub(super) fn separator(prev: &[Run], next: &[Run]) -> &'static str {
    let a = prev.iter().rev().find_map(|r| r.text.chars().next_back());
    let b = next.iter().find_map(|r| r.text.chars().next());
    match (a, b) {
        (Some(a), Some(b)) if !a.is_whitespace() && !b.is_whitespace() && !(cjk(a) && cjk(b)) && !closing(b) && a != '-' => " ",
        _ => "",
    }
}

/// 网页会带入不换行空格、零宽断点与可选连字符。卡面按普通正文排，代码和公式保持原样。
pub(super) fn spaces(runs: &mut [Run]) {
    for r in runs {
        if !matches!(r.mark, Mark::Code | Mark::Math { .. }) && r.text.contains(['\u{a0}', '\u{202f}', '\u{200b}', '\u{ad}', '\u{2028}']) {
            r.text = r.text.replace(['\u{200b}', '\u{ad}'], "").replace(['\u{a0}', '\u{202f}', '\u{2028}'], " ");
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{content::Content, measure};

    #[test]
    fn pasted_text_reflows_at_each_width_without_changing_links_or_source() {
        let first = "从电子文档复制过来的一整段文字会在这里";
        let body = format!("{first}\r\n断开，**保留粗体**和[[双链]]。\r\n\r\nRead the entire paragraph in\none\u{a0}pass with no\u{200b}break.");
        let c = Content::parse(first, &body, 0);
        assert!(c.repeated_title);
        assert_eq!(c.far_title(), first);
        assert_eq!(c.body, format!("{first}断开，保留粗体和双链。\n\nRead the entire paragraph in one pass with nobreak."));
        assert_eq!(&c.body[c.body_spans.iter().find(|s| s.bold).unwrap().range.clone()], "保留粗体");
        assert_eq!(&c.body[c.body_links[0].range.clone()], "双链");
        assert_eq!(c.body_links[0].target, "双链");
        let rows = |w| measure::wrap(&c.body, 15.0, 0.0, w, 100);
        assert!(rows(180.0).len() > rows(340.0).len());
        assert!(rows(340.0).len() > rows(760.0).len());
        assert_eq!(rows(760.0).join("\n"), c.body);
        let edit = Content::typing(first, &body, Some(&c));
        assert!(edit.body.contains("这里\r\n断开"));
        assert!(edit.body.contains("one\u{a0}pass"));
    }

    #[test]
    fn only_a_matching_generated_prefix_is_omitted_in_the_preview() {
        let raw = "First sentence here. And this continues into a much longer single paragraph with many words.";
        let (title, body) = super::split_pasted_prose(raw);
        assert_eq!(title, "First sentence here.");
        assert_eq!(body, raw);
        let c = Content::parse(title, body, 0);
        assert!(c.repeated_title);
        assert_eq!(c.far_title(), title);
        assert!(!Content::parse("First", body, 0).repeated_title);
        assert!(!Content::parse("小标题", "小标题\n另一行", 0).repeated_title);
        let raw = "这段文字因为从排版很宽的文档里复制出来，长到足以让检索标题只截取原来的前面一部分\n文字，接下去是下一行。";
        let (title, body) = super::split_pasted_prose(raw);
        assert_eq!(title.chars().count(), 36);
        let c = Content::parse(title, body, 0);
        assert!(c.repeated_title);
        assert_eq!(c.body, raw.replace('\n', ""));
    }

    #[test]
    fn short_notes_manual_breaks_and_structured_content_keep_their_lines() {
        let sentence = "手动把这段很长的文字断在这个位置";
        for sep in ["  \n", "\\\n", "。\n", "：\n", "\n\n"] {
            let raw = format!("{sentence}{sep}下一行");
            let c = Content::parse("测试", &raw, 0);
            assert!(c.body.contains("\n下一行"), "{raw:?} -> {:?}", c.body);
        }
        for body in ["第一条\n第二条", "清单\n• 第一项\n• 第二项", "第一首诗的第一行\n第一首诗的第二行"] {
            assert_eq!(Content::parse("标题", body, 0).body, body);
        }
        let raw = format!("{sentence}\n下一行");
        assert_eq!(Content::card("", &raw, 0, None, false).body, raw);
        assert!(Content::parse("", &format!("~~~text\n{raw}\n~~~"), 0).body.contains(&raw));
        let list = Content::parse("", &format!("- {sentence}\n- 下一行"), 0);
        assert!(list.body.contains("\n• 下一行"));
    }
}
