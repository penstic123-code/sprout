//! 工具定义：从命令注册表自动生成（命令的 schema 就是工具的 schema）。
//! 命令的 schema 是简化的 JSON：`{ 字段名: "类型说明" }`。转成 JSON Schema 的规则只在这里：
//! 说明里带 `?` 或 `omit` 的字段可省略，其余必填；类型按说明开头猜（number / [x, y] 数组 / [{…}] 对象数组 / a|b 枚举 / 其余文字）。
//! 整段说明原样放进 `description`，模型读它。另外有一个不是命令的工具 `embed`。

use kb_command::Engine;
use serde_json::{json, Map, Value};

use crate::{provider::ToolDef, settings::AiSettings};

pub const EMBED: &str = "embed";

const DESCRIPTIONS: &str = include_str!("../../../assets/prompts/tools.toml");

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

/// 命令注册表里除去不交给模型的命令，加上 `embed`。
pub fn defs(engine: &Engine, ai: &AiSettings) -> Result<Vec<ToolDef>, String> {
    let desc: toml::Table = DESCRIPTIONS.parse().map_err(|e| format!("tools.toml 坏了：{e}"))?;
    let describe = |name: &str| desc.get(name).and_then(|v| v.as_str()).unwrap_or(name).to_string();
    let mut out: Vec<ToolDef> = engine
        .commands()
        .into_iter()
        .filter(|(name, _)| !ai.tools_exclude.iter().any(|x| x == name))
        .map(|(name, schema)| ToolDef { name: name.into(), description: describe(name), schema: input_schema(&schema) })
        .collect();
    out.push(ToolDef {
        name: EMBED.into(),
        description: describe(EMBED),
        schema: json!({ "type": "object", "properties": { "canvas_id": { "type": "string", "description": "region id or name" } }, "required": ["canvas_id"] }),
    });
    Ok(out)
}
