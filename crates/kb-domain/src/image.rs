//! 笔记里的图片写在哪：Markdown 图片行的目标 → 知识库里的相对路径。
//! 白板的卡片、以后的编辑页都从这里取路径，所以规则只有这一份。

use crate::note::NOTES_DIR;

/// 一行 `![说明](目标)` → 目标（原样，未解析）。不是图片行就 None。
pub fn target(line: &str) -> Option<&str> {
    let rest = line.trim().strip_prefix("![")?;
    let open = rest.find("](")?;
    rest[open + 2..].strip_suffix(')')
}

/// 目标 → 知识库里的相对路径（`/` 分隔），照 Markdown 相对链接的读法：
/// 相对写法按笔记所在的文件夹（notes/）解析，`/` 开头按知识库根；`..` 可以走到 notes 外，但不能走出知识库。
/// 认 `<带 空格.png>` 和 `图.png "标题"` 两种写法、`%20` 这类转义。网址（http:、data: ……）不是知识库里的文件，
/// Windows 保留设备名不是文件，都是 None。
pub fn path(target: &str) -> Option<String> {
    let t = target.trim();
    let raw = match t.strip_prefix('<') {
        Some(inner) => inner.split('>').next()?,
        None => t.split_whitespace().next()?,
    };
    let raw = unescape(raw);
    if raw.contains(':') {
        return None;
    }
    let (base, rel) = match raw.strip_prefix('/') {
        Some(r) => (vec![], r),
        None => (vec![NOTES_DIR], raw.as_str()),
    };
    let mut parts = base;
    for seg in rel.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s if reserved(s) => return None,
            s => parts.push(s),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Windows 的保留设备名（CON、NUL、COM1……，带不带扩展名都算）：当文件名打开会碰到设备而不是文件。
fn reserved(seg: &str) -> bool {
    let stem = seg.split('.').next().unwrap_or(seg).to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// `%XX` → 那个字节（URL 的百分号转义，Markdown 里写空格常用 `%20`）；不成对的 `%` 原样留着。
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_like_markdown() {
        let p = |line| target(line).and_then(path);
        assert_eq!(p("![](cup.png)").as_deref(), Some("notes/cup.png"));
        assert_eq!(p("![杯子](img/cup.png \"早上\")").as_deref(), Some("notes/img/cup.png"));
        assert_eq!(p("![](</附件/我的 杯子.png>)").as_deref(), Some("附件/我的 杯子.png"));
        assert_eq!(p("![](../assets/my%20cup.jpg)").as_deref(), Some("assets/my cup.jpg"));
        assert_eq!(p("![](../../out.png)"), None);
        assert_eq!(p("![](https://example.com/a.png)"), None);
        assert_eq!(p("![](con.png)"), None);
        assert_eq!(p("![](img/COM3)"), None);
        assert_eq!(p("不是图"), None);
    }
}
