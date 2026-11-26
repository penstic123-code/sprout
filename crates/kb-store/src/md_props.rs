//! frontmatter 里的属性（design/properties.md）：字段怎么切归 `kb_domain::frontmatter::fields`（导入也用它），
//! 这里只挑出属性、原样写回，所以属性里的续行不会被当成关系，`title:"x"` 也不会丢。

use kb_domain::{frontmatter, node::RESERVED_KEYS, Props};

/// 属性：不在 `RESERVED_KEYS` 里的字段，原文按文件里的先后。
pub fn parse(head: &str) -> Props {
    frontmatter::fields(head).into_iter().filter(|(k, _)| !RESERVED_KEYS.contains(k)).map(|(k, raw)| (k.to_string(), raw)).collect()
}

pub fn render(props: &Props) -> String {
    props.iter().map(|(k, raw)| format!("{k}:{raw}\n")).collect()
}
