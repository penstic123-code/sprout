//! 工具定义：从命令注册表自动生成，AI（kb-ai）和 MCP（kb-mcp）共用这一个入口（命令的 schema 就是工具的 schema）。
//! 命令的 schema 是简化的 JSON：`{ 字段名: "类型说明" }`。转成 JSON Schema 的规则只在这里：
//! 说明里带 `?` 或 `omit` 的字段可省略，其余必填；类型按说明开头猜（number / [x, y] 数组 / [{…}] 对象数组 / a|b 枚举 / 其余文字）。
//! 整段说明原样放进 `description`，模型读它。

use serde_json::{json, Map, Value};

use crate::Engine;

const DESCRIPTIONS: &str = include_str!("../../../assets/prompts/tools.toml");

/// 一个工具：名字、说明、参数的 JSON Schema。
#[derive(Clone, Debug)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

/// 工具说明表里查一个名字（不是命令的工具，如 embed、board_summary，也从这里取说明）。
pub fn describe(name: &str) -> Result<String, String> {
    let desc: toml::Table = DESCRIPTIONS.parse().map_err(|e| format!("tools.toml 坏了：{e}"))?;
    Ok(desc.get(name).and_then(|v| v.as_str()).unwrap_or(name).to_string())
}

fn kind(spec: &str) -> Value {
    let head = spec.split(['?', '(', ' ']).next().unwrap_or("");
    if head == "number" {
        json!({ "type": "number" })
    } else if spec.starts_with("[{") {
        json!({ "type": "array", "items": { "type": "object" } })
    } else if spec.starts_with('[') {
        json!({ "type": "array", "items": { "type": "number" } })
    } else if head.contains('|') && !head.contains('<') {
        json!({ "type": "string", "enum": head.split('|').collect::<Vec<_>>() })
    } else {
        json!({ "type": "string" })
    }
}

fn input_schema(schema: &Value) -> Value {
    let mut props = Map::new();
    let mut required = Vec::new();
    for (field, spec) in schema.as_object().into_iter().flatten() {
        let spec = spec.as_str().unwrap_or("");
        let mut p = kind(spec);
        p["description"] = json!(spec);
        props.insert(field.clone(), p);
        if !spec.contains('?') && !spec.contains("omit") {
            required.push(field.clone());
        }
    }
    json!({ "type": "object", "properties": props, "required": required })
}

/// 命令注册表里的命令（去掉 `exclude` 里的名字）变成工具。
pub fn tool_specs(engine: &Engine, exclude: &[String]) -> Result<Vec<ToolSpec>, String> {
    engine
        .commands()
        .into_iter()
        .filter(|(name, _)| !exclude.iter().any(|x| x == name))
        .map(|(name, schema)| Ok(ToolSpec { name: name.into(), description: describe(name)?, schema: input_schema(&schema) }))
        .collect()
}
