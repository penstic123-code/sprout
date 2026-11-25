//! 卡片属性（design/properties.md）：frontmatter 里软件不认识的普通字段，如 `due: 2026-11-30`、`done: true`。
//! 原文存在 `Node::props`（kb-store md.rs 读写），（冒号后面的文字，连同缩进的续行），写回时一字不改；类型不存，读的时候按值的样子认。

use serde_json::json;

/// 认出来的值。日期只认 `YYYY-MM-DD`（后面可以跟时间），存成那十个字：ISO 日期按字面比就是按时间比。
#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Text(String),
    Number(f64),
    Date(String),
    Bool(bool),
    List(Vec<String>),
}

impl Value {
    /// 类型名：给表格列、AI 看。
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Text(_) => "text",
            Self::Number(_) => "number",
            Self::Date(_) => "date",
            Self::Bool(_) => "bool",
            Self::List(_) => "list",
        }
    }

    /// 给调用方的 JSON：日期是 `YYYY-MM-DD` 字符串，类型另由 `kind` 说。
    pub fn json(&self) -> serde_json::Value {
        match self {
            Self::Text(s) | Self::Date(s) => json!(s),
            Self::Number(n) => json!(n),
            Self::Bool(b) => json!(b),
            Self::List(l) => json!(l),
        }
    }

    /// 看板分组用的文字：列表拆成每一项（一张卡可以出现在几列）。
    pub fn words(&self) -> Vec<String> {
        match self {
            Self::Text(s) | Self::Date(s) => vec![s.clone()],
            Self::Number(n) => vec![n.to_string()],
            Self::Bool(b) => vec![b.to_string()],
            Self::List(l) => l.clone(),
        }
    }
}

/// 一张卡的全部属性，按文件里的先后，值已认好类型（read、query 的输出）。
pub fn of(snap: &kb_domain::Snapshot, id: kb_domain::Id) -> serde_json::Map<String, serde_json::Value> {
    snap.props.get(&id).into_iter().flatten().map(|(k, raw)| (k.clone(), value(raw).json())).collect()
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10 && b[..10].iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() }) && (b.len() == 10 || matches!(b[10], b'T' | b' '))
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    serde_json::from_str::<String>(s).ok().or_else(|| s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')).map(String::from)).unwrap_or_else(|| s.to_string())
}

/// 一个单行的值：加了引号的一律是文字；否则依次认 true/false、数字、日期，都不是就是文字。
fn scalar(s: &str) -> Value {
    let s = s.trim();
    if s.starts_with('"') || s.starts_with('\'') {
        return Value::Text(unquote(s));
    }
    match s {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ if is_date(s) => Value::Date(s[..10].to_string()),
        _ => s.parse::<f64>().ok().filter(|n| n.is_finite()).map_or_else(|| Value::Text(s.to_string()), Value::Number),
    }
}

/// 原文 → 值。`[甲, 乙]` 和下一行起的 `- 甲` 都是列表；别的多行写法（嵌套表）原样当文字。
pub fn value(raw: &str) -> Value {
    let mut lines = raw.lines();
    let first = lines.next().unwrap_or("").trim();
    if first.is_empty() {
        let items: Option<Vec<String>> = lines.clone().map(|l| l.trim().strip_prefix("- ").map(unquote)).collect();
        return items.filter(|i| !i.is_empty()).map_or_else(|| Value::Text(raw.trim().to_string()), Value::List);
    }
    if let Some(inner) = first.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
        let items = serde_json::from_str::<Vec<String>>(first).unwrap_or_else(|_| inner.split(',').map(unquote).filter(|i| !i.is_empty()).collect());
        return Value::List(items);
    }
    scalar(first)
}

/// 一段文字写成原文：读回来还是这段字时直接写，否则（会被当成语法的、带换行的）写成 JSON 引号。
/// 直接写的 `2026-11-30`、`12`、`true` 读回来是日期、数字、真假，这正是"按值认类型"。
pub fn text_raw(s: &str) -> String {
    let plain = !s.is_empty()
        && s == s.trim()
        && !s.contains(['\n', '\r'])
        && !s.contains(": ")
        && !s.contains(" #")
        && !s.starts_with(['[', ']', '{', '}', '"', '\'', '#', '&', '*', '!', '|', '>', '%', '@', '`', '-', '?', ',']);
    if plain {
        format!(" {s}")
    } else {
        format!(" {}", serde_json::to_string(s).expect("字符串必能转 JSON"))
    }
}

/// 列表写成单行 JSON 数组（和 aliases 一样）。
pub fn list_raw(items: &[String]) -> String {
    format!(" {}", serde_json::to_string(items).expect("字符串列表必能转 JSON"))
}

/// 属性名能不能用：非空、不以空白或 `-` `#` 开头、不含冒号和换行、不是保留字段。
pub fn key_ok(k: &str) -> bool {
    !k.is_empty() && k == k.trim() && !k.starts_with(['-', '#']) && !k.contains([':', '\n']) && !kb_domain::node::RESERVED_KEYS.contains(&k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_types() {
        assert_eq!(value(" 2026-11-30"), Value::Date("2026-11-30".into()));
        assert_eq!(value(" true"), Value::Bool(true));
        assert_eq!(value(" 3.5"), Value::Number(3.5));
        assert_eq!(value(" [甲, \"乙\"]"), Value::List(vec!["甲".into(), "乙".into()]));
        assert_eq!(value("\n  - 甲\n  - 乙"), Value::List(vec!["甲".into(), "乙".into()]));
        assert_eq!(value(" \"2026-11-30\""), Value::Text("2026-11-30".into()));
        for s in ["读书", "a: b", "- x", "[x"] {
            assert_eq!(value(&text_raw(s)), Value::Text(s.into()), "{s}");
        }
    }
}
