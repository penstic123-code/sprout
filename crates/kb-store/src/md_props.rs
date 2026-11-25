//! frontmatter 里的属性（design/properties.md）：软件不认的顶层字段，原文进 `Note::props`，写回一字不改。
//! 和 md.rs 分开：md.rs 只管它认的字段，这里只管"其余的"，两边互不碰。

use kb_domain::{node::RESERVED_KEYS, Props};

/// 顶层一行 `名:原文`；缩进的、`- ` 开头的行是上一个字段的续行。认的字段（和它的续行）跳过。
pub fn parse(head: &str) -> Props {
    let mut props: Props = Vec::new();
    let mut mine = false;
    for line in head.lines() {
        let top = !line.starts_with([' ', '\t', '-', '#']);
        match line.split_once(':').filter(|_| top) {
            Some((k, raw)) => {
                mine = !RESERVED_KEYS.contains(&k) && !k.is_empty();
                if mine {
                    props.push((k.to_string(), raw.to_string()));
                }
            }
            None if mine && !top => {
                let raw = &mut props.last_mut().expect("mine 时至少有一个").1;
                raw.push('\n');
                raw.push_str(line);
            }
            None => mine = false,
        }
    }
    props
}

pub fn render(props: &Props) -> String {
    props.iter().map(|(k, raw)| format!("{k}:{raw}\n")).collect()
}
