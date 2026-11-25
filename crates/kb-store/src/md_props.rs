//! frontmatter 切成顶层字段（design/properties.md）。md.rs 认的字段和属性都从这一个切法来，
//! 所以"哪行属于哪个字段"只有一种理解：属性里的续行不会被当成关系，`title:"x"` 也不会丢。

use kb_domain::{node::RESERVED_KEYS, Props};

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

/// 属性：不在 `RESERVED_KEYS` 里的字段，原文按文件里的先后。
pub fn parse(head: &str) -> Props {
    fields(head).into_iter().filter(|(k, _)| !RESERVED_KEYS.contains(k)).map(|(k, raw)| (k.to_string(), raw)).collect()
}

pub fn render(props: &Props) -> String {
    props.iter().map(|(k, raw)| format!("{k}:{raw}\n")).collect()
}
