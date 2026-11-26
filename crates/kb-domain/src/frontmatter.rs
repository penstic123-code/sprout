//! frontmatter 的唯一读法（design/data.md 3.2、properties.md）：切出开头、字段、别名。
//! 存储读自己的笔记文件、导入读别处（Obsidian）的笔记，都从这里切，所以"哪行属于哪个字段"只有一种理解。
//! 只认格式，不认字段的意思：哪些字段是软件自己的（`node::RESERVED_KEYS`）由调用方按名字分派。

/// 文件开头没有 `---`。
pub const NO_HEAD: &str = "缺少 frontmatter";

/// 切成开头（BOM、`---` 和它的换行）、frontmatter（不含两条 `---`）和正文。
/// 认 BOM 和 CRLF：Windows 上的编辑器常这样存，认不出就当成没有 frontmatter，同一个文件会被收编出第二个 id。
pub fn split(text: &str) -> Result<(&str, &str, &str), String> {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = t.strip_prefix("---\n").or_else(|| t.strip_prefix("---\r\n")).ok_or(NO_HEAD)?;
    let pre = &text[..text.len() - rest.len()];
    // 结束行是单独一行 `---`，后面是换行或文件结尾。
    let mut from = 0;
    while let Some(i) = rest[from..].find("\n---") {
        let at = from + i;
        let after = &rest[at + 4..];
        if let Some(body) = after.strip_prefix('\n').or_else(|| after.strip_prefix("\r\n")).or(after.is_empty().then_some("")) {
            let head = &rest[..at];
            return Ok((pre, head.strip_suffix('\r').unwrap_or(head), body));
        }
        from = at + 1;
    }
    Err("frontmatter 没有结束".into())
}

/// 顶层一行 `名:原文` 开始一个字段；缩进的、`- ` 或 `#` 开头的、空行都是上一个字段的续行
/// （空行算续行，否则 `notes: |` 块里的空行会把后面的缩进行切掉）。别的顶层行不是字段，跳过。
pub fn fields(head: &str) -> Vec<(&str, String)> {
    let mut out: Vec<(&str, String)> = Vec::new();
    let mut open = false;
    for line in head.lines() {
        let top = !line.trim().is_empty() && !line.starts_with([' ', '\t', '-', '#']);
        match line.split_once(':').filter(|(k, _)| top && !k.is_empty()) {
            Some((k, raw)) => {
                out.push((k, raw.to_string()));
                open = true;
            }
            None if open && !top => {
                let raw = &mut out.last_mut().expect("open 时至少有一个").1;
                raw.push('\n');
                raw.push_str(line);
            }
            None => open = false,
        }
    }
    out
}

/// `aliases` 字段的原文 → 别名。三种写法都认：软件写出的 JSON 数组、手写的 `[甲, 乙]`、
/// 冒号后面空着时续行里的 `- 甲`（Obsidian 的多行写法，别的续行不算）。
pub fn aliases(raw: &str) -> Vec<String> {
    let unquote = |a: &str| a.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
    if raw.lines().next().unwrap_or("").trim().is_empty() {
        return raw.lines().filter_map(|l| l.trim().strip_prefix("- ")).map(unquote).collect();
    }
    let v = raw.trim();
    serde_json::from_str(v).unwrap_or_else(|_| v.trim_matches(|c| c == '[' || c == ']').split(',').map(unquote).filter(|a| !a.is_empty()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_three_ways() {
        assert_eq!(aliases(" [\"甲\",\"乙\"]"), ["甲", "乙"]);
        assert_eq!(aliases(" [甲, 乙]"), ["甲", "乙"]);
        assert_eq!(aliases("\n  - 甲\n  - '乙'"), ["甲", "乙"]);
    }
}
