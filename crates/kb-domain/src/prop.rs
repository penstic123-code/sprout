//! 卡片属性的值和查询的写法（design/properties.md）。属性原文存在 `Note::props`，类型不存，读的时候按值的样子认；
//! 认法放在 domain，是因为命令层（查询、出行）和以后的画面层（格子里怎么画）要认得一样。
//! 查询只有数据定义在这里（视图组件要把它存进 `Component::data`）；怎么跑在 kb-command query.rs。

use serde::{Deserialize, Serialize};

/// 认出来的值。日期是 `YYYY-MM-DD`，有时刻再加 `THH:MM`：ISO 日期按字面比就是按时间比。
#[derive(Clone, PartialEq, Debug)]
pub enum Value {
    Text(String),
    /// 数字留原文：转 f64 会把 13800000000 写成 13800000000.0；比较时才转。
    Number(String),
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

    /// 给调用方的 JSON：日期是字符串，类型另由 `kind` 说。
    pub fn json(&self) -> serde_json::Value {
        match self {
            Self::Text(s) | Self::Date(s) => serde_json::json!(s),
            Self::Number(n) => n.parse::<serde_json::Number>().map_or_else(|_| serde_json::json!(n), serde_json::Value::Number),
            Self::Bool(b) => serde_json::json!(b),
            Self::List(l) => serde_json::json!(l),
        }
    }

    /// 看板分组用的文字：列表拆成每一项（一张卡可以出现在几列）。
    pub fn words(&self) -> Vec<String> {
        match self {
            Self::Text(s) | Self::Date(s) | Self::Number(s) => vec![s.clone()],
            Self::Bool(b) => vec![b.to_string()],
            Self::List(l) => l.clone(),
        }
    }
}

/// `YYYY-MM-DD`，后面可以跟 `T` 或空格；紧接着是 `HH:MM` 就连时刻一起留（统一写成 `T`），否则只留日期十个字。
fn date(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let day = b.len() >= 10 && b[..10].iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() });
    if !day || !(b.len() == 10 || matches!(b[10], b'T' | b' ')) {
        return None;
    }
    let time = s.get(11..16).filter(|t| t.as_bytes()[2] == b':' && [0, 1, 3, 4].iter().all(|&i| t.as_bytes()[i].is_ascii_digit()));
    Some(time.map_or_else(|| s[..10].to_string(), |t| format!("{}T{t}", &s[..10])))
}

/// 只认普通写法的整数和小数（`-3`、`12`、`3.5`）；`007`、`1e5`、`0x10` 这类当文字，免得改了原样。
fn is_number(s: &str) -> bool {
    let d = s.strip_prefix('-').unwrap_or(s);
    let (int, frac) = d.split_once('.').map_or((d, None), |(i, f)| (i, Some(f)));
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit());
    digits(int) && (int == "0" || !int.starts_with('0')) && frac.is_none_or(digits)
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
        _ if is_number(s) => Value::Number(s.to_string()),
        _ => date(s).map_or_else(|| Value::Text(s.to_string()), Value::Date),
    }
}

/// 原文 → 值。`[甲, 乙]` 和下一行起的 `- 甲` 都是列表；别的多行写法（嵌套表）原样当文字。
pub fn value(raw: &str) -> Value {
    let mut lines = raw.lines();
    let first = lines.next().unwrap_or("").trim();
    if first.is_empty() {
        let items: Option<Vec<String>> = lines.clone().filter(|l| !l.trim().is_empty()).map(|l| l.trim().strip_prefix("- ").map(unquote)).collect();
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

/// 软件自己记账用的属性：照常存、照常导出和 `read`，只是不当成一列、一项摆给人看。哪些算只在这里。
pub fn internal(key: &str) -> bool {
    key == crate::origin::KEY || key == crate::excerpt::KEY || key == crate::board::READING_BOOK
}

/// 一个属性的原文：按键找，库里所有读属性的地方都走这一处。
pub fn get<'a>(props: &'a [(String, String)], key: &str) -> Option<&'a str> {
    props.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// 这张卡的某个属性认出来的值；卡没有这个属性是 None。
pub fn of(snap: &crate::Snapshot, id: crate::Id, key: &str) -> Option<Value> {
    get(snap.props.get(&id)?, key).map(value)
}

/// 颜色属性名（区域色名）：卡包的颜色和目标的颜色共用这一个键（design/recall.md「卡包」）。
pub const COLOR: &str = "color";

/// 改一个属性：已有的原地改，新的加在最后，`None` 删掉。改属性只走这一处（set_property、卡包命令）。
pub fn set(props: &mut crate::Props, key: &str, raw: Option<String>) {
    let at = props.iter().position(|(k, _)| k == key);
    match (at, raw) {
        (Some(i), Some(r)) => props[i].1 = r,
        (None, Some(r)) => props.push((key.to_string(), r)),
        (Some(i), None) => drop(props.remove(i)),
        (None, None) => {}
    }
}

/// 属性名能不能用：非空、不以空白或 `-` `#` 开头、不含冒号和换行、不是保留字段。
pub fn key_ok(k: &str) -> bool {
    !k.is_empty() && k == k.trim() && !k.starts_with(['-', '#']) && !k.contains([':', '\n']) && !crate::node::RESERVED_KEYS.contains(&k)
}

/// 查询：一组卡 → 筛选 → 排序 → 可选分组。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Query {
    /// 只看这张枢纽卡的成员（`children`）；不写就是所有没退场的卡。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<String>,
    /// 都满足才留下。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub filter: Vec<Cond>,
    /// 依次比较；缺这个属性的排最后。最后按标题。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sort: Vec<Order>,
    /// 看板：按这个属性的值分列（列表值的卡在每一项的列里都出现）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cond {
    pub key: String,
    pub op: Op,
    /// 写法和 frontmatter 一样，按同样的规则认类型；`today` 是今天的日期。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Eq,
    /// 不等于；缺这个属性也算（"没做完" = `done ne true`）。
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// 列表里有这一项，或文字里含这段。
    Has,
    Exists,
    Missing,
}

pub const OPS: &[&str] = &["eq", "ne", "lt", "le", "gt", "ge", "has", "exists", "missing"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub key: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub desc: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_types() {
        assert_eq!(value(" 2026-11-30"), Value::Date("2026-11-30".into()));
        assert_eq!(value(" 2026-11-30 09:30"), Value::Date("2026-11-30T09:30".into()));
        assert_eq!(value(" 2026-11-30T09:30:15"), Value::Date("2026-11-30T09:30".into()));
        assert_eq!(value(" 2026-11-30 到期"), Value::Date("2026-11-30".into()));
        assert_eq!(value(" true"), Value::Bool(true));
        assert_eq!(value(" 3.5"), Value::Number("3.5".into()));
        assert_eq!(value(" 007"), Value::Text("007".into()));
        assert_eq!(value(" [甲, \"乙\"]"), Value::List(vec!["甲".into(), "乙".into()]));
        assert_eq!(value("\n  - 甲\n  - 乙"), Value::List(vec!["甲".into(), "乙".into()]));
        assert_eq!(value(" \"2026-11-30\""), Value::Text("2026-11-30".into()));
        for s in ["读书", "a: b", "- x", "[x"] {
            assert_eq!(value(&text_raw(s)), Value::Text(s.into()), "{s}");
        }
    }
}

/// 锁定（ui-redesign.md「白板编辑规矩」）：卡写着 `locked: true` 就不能拖、不能改大小，选中框换淡墨 + 小锁。
/// 浮条"⋯ › 锁定"写它（B4b）；白板只读。
pub const LOCKED: &str = "locked";

/// 这张卡（节点）是不是写着 key: true。
pub fn flag(snap: &crate::Snapshot, node: crate::Id, key: &str) -> bool {
    of(snap, node, key) == Some(Value::Bool(true))
}
