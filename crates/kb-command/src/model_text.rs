//! 工具结果的统一出口（design/tokens.md 第 3、4 节）：给模型看的文字只在这里排。AI（kb-ai）和 MCP（kb-mcp）共用，命令自己不管格式。
//! 五条规则对所有命令一样：对象数组键相同写成表；数字取整；空的不写；长 id 换成短编号 `#n`；太长按行截断。
//! 短编号是全库一张表（`Store::short_ids`）：同一张卡在所有会话、整理和 MCP 里号码一样，永不变。
//! `decode` 是反向：模型传来的 `#n` 换回长 id。

use std::collections::HashMap;

use kb_domain::{Id, Store};
use serde::Deserialize;
use serde_json::{Number, Value};

use crate::schema::{ARGS_MARK, ID_MARK};
use crate::{Ctx, Engine};

/// 规则 5 的上限：`defaults.toml` 的 `[output]`。
#[derive(Clone, Debug, Deserialize)]
pub struct OutputSettings {
    pub max_chars: usize,
}

/// 长 id 和短编号互换。`Store` 自带；测试用内存的就行。
pub trait ShortIds {
    fn short(&self, ids: &[Id]) -> Result<Vec<u32>, String>;
    fn long(&self, n: u32) -> Result<Option<Id>, String>;
}

impl<S: Store + ?Sized> ShortIds for S {
    fn short(&self, ids: &[Id]) -> Result<Vec<u32>, String> {
        self.short_ids(ids).map_err(|e| e.to_string())
    }
    fn long(&self, n: u32) -> Result<Option<Id>, String> {
        self.long_id(n).map_err(|e| e.to_string())
    }
}

/// 一次工具调用的结果：`raw` 给要读字段的代码（组件卡、操作 id），`text` 给模型。
pub struct ToolOut {
    pub raw: Value,
    pub text: String,
}

/// 唯一的工具入口：参数里的 `#n` 换回长 id，执行，结果排成文字。
pub fn tool_call(engine: &Engine, name: &str, mut args: Value, ctx: &Ctx) -> Result<ToolOut, String> {
    decode(&engine.schema(name).map_err(|e| e.to_string())?, &mut args, engine.store())?;
    let raw = engine.exec(name, args, ctx).map_err(|e| e.to_string())?;
    let text = render(&raw, engine.store(), &engine.settings().output)?;
    Ok(ToolOut { raw, text })
}

/// 规则 1 到 5。
pub fn render(v: &Value, ids: &(impl ShortIds + ?Sized), s: &OutputSettings) -> Result<String, String> {
    Ok(clip(compact(v, ids)?, s.max_chars))
}

/// 规则 1 到 4（没有长度上限）：整理第二步的材料用它。
pub fn compact(v: &Value, ids: &(impl ShortIds + ?Sized)) -> Result<String, String> {
    let mut found = Vec::new();
    collect(v, &mut found);
    let map = numbers(&found, ids)?;
    let mut out = Vec::new();
    match v {
        Value::Object(_) | Value::Array(_) => put(v, &map, 0, &mut out),
        _ => out.push(scalar(v, &map)),
    }
    Ok(out.join("\n"))
}

/// 一段文字里的长 id 换成短编号（白板概要的行）。
pub fn shorten(text: &str, ids: &(impl ShortIds + ?Sized)) -> Result<String, String> {
    let found: Vec<Id> = spans(text).into_iter().map(|(_, id)| id).collect();
    Ok(replace(text, &numbers(&found, ids)?))
}

/// 白板概要的行：每行里的长 id 换成短编号，行数不变（标题里没有换行）。
pub fn shorten_lines(lines: &[String], ids: &(impl ShortIds + ?Sized)) -> Result<Vec<String>, String> {
    Ok(shorten(&lines.join("\n"), ids)?.split('\n').map(String::from).collect())
}

/// 模型传来的参数：按命令的 schema 走，标了 `ID_MARK` 的参数里整个字符串是 `#n` 的换回长 id；其他文字不动（笔记正文里的 # 是它自己的意思）。
/// batch 每一步的 `args` 按那一步命令自己的 schema 走。
pub fn decode(schema: &Value, v: &mut Value, ids: &(impl ShortIds + ?Sized)) -> Result<(), String> {
    match v {
        Value::String(s) if schema[ID_MARK] == true => {
            if let Some(n) = s.strip_prefix('#').and_then(|d| d.parse::<u32>().ok())
                && let Some(long) = ids.long(n)?
            {
                *s = long.to_string();
            }
        }
        Value::Array(a) => a.iter_mut().try_for_each(|x| decode(&schema["items"], x, ids))?,
        Value::Object(m) => {
            let step = m.get("name").and_then(Value::as_str).and_then(crate::commands::find).map(|c| c.schema());
            for (k, x) in m.iter_mut() {
                match (&step, schema["properties"][k.as_str()][ARGS_MARK] == true) {
                    (Some(s), true) => decode(s, x, ids)?,
                    _ => decode(&schema["properties"][k.as_str()], x, ids)?,
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// 文字里 26 位的 id（前后不是字母数字）：(起点, id)。
fn spans(s: &str) -> Vec<(usize, Id)> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if !b[i].is_ascii_alphanumeric() {
            i += 1;
            continue;
        }
        let end = (i..b.len()).find(|&j| !b[j].is_ascii_alphanumeric()).unwrap_or(b.len());
        if end - i == 26
            && let Ok(id) = s[i..end].parse()
        {
            out.push((i, id));
        }
        i = end;
    }
    out
}

fn collect(v: &Value, out: &mut Vec<Id>) {
    match v {
        Value::String(s) => out.extend(spans(s).into_iter().map(|(_, id)| id)),
        Value::Array(a) => a.iter().for_each(|x| collect(x, out)),
        Value::Object(m) => m.values().for_each(|x| collect(x, out)),
        _ => {}
    }
}

/// 一次把出现的 id 全部换成号（只在有 id 时才问存储）。
fn numbers(found: &[Id], ids: &(impl ShortIds + ?Sized)) -> Result<HashMap<Id, u32>, String> {
    let mut uniq = found.to_vec();
    uniq.sort();
    uniq.dedup();
    if uniq.is_empty() {
        return Ok(HashMap::new());
    }
    Ok(uniq.iter().copied().zip(ids.short(&uniq)?).collect())
}

fn replace(s: &str, map: &HashMap<Id, u32>) -> String {
    let (mut out, mut at) = (String::new(), 0);
    for (i, id) in spans(s) {
        out.push_str(&s[at..i]);
        out.push_str(&format!("#{}", map[&id]));
        at = i + 26;
    }
    out.push_str(&s[at..]);
    out
}

fn empty(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(m) => m.is_empty(),
        _ => false,
    }
}

fn scalar_like(v: &Value) -> bool {
    !matches!(v, Value::Array(_) | Value::Object(_))
}

/// 规则 2：小数不小于 10 取整，小于 10 留两位（去掉末尾的零）；整数原样。
fn number(n: &Number) -> String {
    match n.as_f64() {
        Some(f) if n.is_f64() => {
            if f.abs() >= 10.0 {
                format!("{f:.0}")
            } else {
                format!("{f:.2}").trim_end_matches('0').trim_end_matches('.').to_string()
            }
        }
        _ => n.to_string(),
    }
}

fn scalar(v: &Value, map: &HashMap<Id, u32>) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => number(n),
        Value::String(s) => replace(s, map),
        _ => unreachable!("只给标量"),
    }
}

/// 表里的一格：标量，或一串标量（用逗号连起来）。
fn cellable(v: &Value) -> bool {
    scalar_like(v) || v.as_array().is_some_and(|a| a.iter().all(scalar_like))
}

fn cell(v: &Value, map: &HashMap<Id, u32>) -> String {
    match v {
        Value::Array(a) => a.iter().map(|e| scalar(e, map)).collect::<Vec<_>>().join(", "),
        _ => scalar(v, map),
    }
}

/// 规则 1：非空数组，元素都是键相同、值都是标量（或标量数组）的对象。
fn is_table(a: &[Value]) -> bool {
    let keys = |v: &Value| v.as_object().filter(|m| m.values().all(cellable)).map(|m| m.keys().cloned().collect::<Vec<_>>());
    a.first().and_then(keys).is_some_and(|k| a.iter().all(|x| keys(x).as_ref() == Some(&k)))
}

/// 表：第一行列名，每行一项，` | ` 分隔；整列都空的不写。
fn table(a: &[Value], map: &HashMap<Id, u32>, ind: usize, out: &mut Vec<String>) {
    let cols: Vec<&String> = a[0].as_object().expect("is_table 查过").keys().filter(|k| a.iter().any(|r| !empty(&r[k.as_str()]))).collect();
    let pad = " ".repeat(ind);
    out.push(format!("{pad}{}", cols.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(" | ")));
    for r in a {
        let cells: Vec<String> = cols.iter().map(|c| cell(&r[c.as_str()], map).replace('\n', " ")).collect();
        out.push(format!("{pad}{}", cells.join(" | ")));
    }
}

/// 规则 1、3：对象一行一个 `键: 值`，嵌套缩两格；空的不写。
fn put(v: &Value, map: &HashMap<Id, u32>, ind: usize, out: &mut Vec<String>) {
    let pad = " ".repeat(ind);
    match v {
        Value::Object(m) => {
            for (k, x) in m.iter().filter(|(_, x)| !empty(x)) {
                match x {
                    Value::Array(a) if a.iter().all(scalar_like) => {
                        out.push(format!("{pad}{k}: {}", a.iter().filter(|e| !empty(e)).map(|e| scalar(e, map)).collect::<Vec<_>>().join(", ")))
                    }
                    Value::Array(_) | Value::Object(_) => {
                        out.push(format!("{pad}{k}:"));
                        put(x, map, ind + 2, out);
                    }
                    _ => out.push(format!("{pad}{k}: {}", scalar(x, map))),
                }
            }
        }
        Value::Array(a) if is_table(a) => table(a, map, ind, out),
        Value::Array(a) => {
            for e in a.iter().filter(|e| !empty(e)) {
                let mut sub = Vec::new();
                put(e, map, ind + 2, &mut sub);
                // 第一行的缩进换成 `- `。
                sub[0] = format!("{pad}- {}", sub[0].trim_start());
                out.extend(sub);
            }
        }
        _ => out.push(format!("{pad}{}", scalar(v, map))),
    }
}

/// 规则 5：在行边界截断，末尾写还有多少行。第一行就超长时只切这一行，不然什么都读不到。
pub fn clip(text: String, max: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let (mut used, mut kept) = (0, 0);
    for l in &lines {
        let n = l.chars().count() + 1;
        if used + n > max {
            break;
        }
        used += n;
        kept += 1;
    }
    if kept == lines.len() {
        return text;
    }
    let mut out: Vec<String> = lines[..kept].iter().map(|l| l.to_string()).collect();
    if kept == 0 {
        out.push(lines[0].chars().take(max).collect());
        kept = 1;
    }
    out.push(format!("（另有 {} 行，缩小范围再查）", lines.len() - kept));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    /// 内存里的短编号表：和 kb-store 一样按第一次出现的顺序给号。
    #[derive(Default)]
    struct Mem(Mutex<Vec<Id>>);

    impl ShortIds for Mem {
        fn short(&self, ids: &[Id]) -> Result<Vec<u32>, String> {
            let mut t = self.0.lock().unwrap();
            Ok(ids
                .iter()
                .map(|id| {
                    let at = t.iter().position(|x| x == id).unwrap_or_else(|| {
                        t.push(*id);
                        t.len() - 1
                    });
                    at as u32 + 1
                })
                .collect())
        }
        fn long(&self, n: u32) -> Result<Option<Id>, String> {
            Ok(self.0.lock().unwrap().get((n as usize).wrapping_sub(1)).copied())
        }
    }

    const S: OutputSettings = OutputSettings { max_chars: 8000 };

    #[test]
    fn id_round_trip_and_stable_numbers() {
        let mem = Mem::default();
        let (a, b) = (Id(1), Id(2));
        // Mem 按排序后的 id 给号：a 先于 b。
        let out = render(&json!({ "id": a.to_string(), "text": format!("见 {b} 和 {a}。") }), &mem, &S).unwrap();
        assert_eq!(out, "id: #1\ntext: 见 #2 和 #1。");
        // 取真命令的 schema：id 参数换，文字参数不动；erase 的 strokes、batch 步骤里的参数也要换。
        let mut args = json!({ "node": "#2", "title": "#1", "body": "# 标题 #1", "members": ["#1", "#9"] });
        decode(&crate::commands::find("propose_topic").unwrap().schema(), &mut args, &mem).unwrap();
        assert_eq!(args, json!({ "node": "#2", "title": "#1", "body": "# 标题 #1", "members": [a.to_string(), "#9"] }));
        let mut args = json!({ "strokes": ["#2"] });
        decode(&crate::commands::find("erase").unwrap().schema(), &mut args, &mem).unwrap();
        assert_eq!(args, json!({ "strokes": [b.to_string()] }));
        let mut args = json!({ "commands": [{ "name": "patch", "args": { "node": "#1", "title": "#2" } }] });
        decode(&crate::commands::find("batch").unwrap().schema(), &mut args, &mem).unwrap();
        assert_eq!(args, json!({ "commands": [{ "name": "patch", "args": { "node": a.to_string(), "title": "#2" } }] }));
        // 再看到同一个 id，号码不变。
        assert_eq!(shorten(&b.to_string(), &mem).unwrap(), "#2");
    }

    #[test]
    fn rules_table_numbers_empty_clip() {
        let mem = Mem::default();
        let v = json!({
            "nodes": [{ "title": "甲", "x": 123.456, "sim": 0.5, "note": null }, { "title": "乙", "x": 7.0, "sim": 0.123, "note": "" }],
            "flag": false, "none": null, "list": [], "n": 42,
        });
        let out = render(&v, &mem, &S).unwrap();
        assert_eq!(out, "flag: false\nn: 42\nnodes:\n  sim | title | x\n  0.5 | 甲 | 123\n  0.12 | 乙 | 7");
        let text = (0..10).map(|i| format!("第{i}行")).collect::<Vec<_>>().join("\n");
        assert_eq!(clip(text, 20), "第0行\n第1行\n第2行\n第3行\n第4行\n（另有 5 行，缩小范围再查）");
    }
}
