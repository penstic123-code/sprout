//! 工具定义：从命令注册表自动生成，AI（kb-ai）和 MCP（kb-mcp）共用这一个入口。
//! 命令自己声明 JSON Schema（顶层 description 是用途），这里不再猜：description 取出来当工具说明，其余原样当参数 schema。
//! `tools.toml` 只放不是命令的工具（embed、board_summary）的说明。

use serde_json::Value;

use crate::schema::{ARGS_MARK, ID_MARK};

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

/// 给模型看的 schema 去掉只给程序看的东西：`#n` 解码标记（解码按命令自己的原 schema 走）、空说明、空的 required。
pub fn slim(schema: &mut Value) {
    match schema {
        Value::Object(m) => {
            m.remove(ID_MARK);
            m.remove(ARGS_MARK);
            // `description`、`required` 也可能是参数名（值是对象），只删空字符串和空数组。
            if m.get("description").is_some_and(|d| d == "") {
                m.remove("description");
            }
            if m.get("required").and_then(Value::as_array).is_some_and(Vec::is_empty) {
                m.remove("required");
            }
            m.values_mut().for_each(slim);
        }
        Value::Array(a) => a.iter_mut().for_each(slim),
        _ => {}
    }
}

/// 命令注册表里交给 AI、MCP 的命令变成工具：只归用户的（`Traits::user_only`）一律不给，再去掉调用方禁用的 `exclude`。
/// 调用方执行时把同一份 `exclude` 放进 `Ctx::deny`，batch 里也就绕不过。
pub fn tool_specs(exclude: &[String]) -> Vec<ToolSpec> {
    crate::commands::ALL
        .iter()
        .filter(|c| !c.traits().user_only && !exclude.iter().any(|x| x == c.name()))
        .map(|c| {
            let (name, mut schema) = (c.name(), c.schema());
            let description = schema.as_object_mut().and_then(|m| m.remove("description")).and_then(|d| d.as_str().map(String::from)).unwrap_or_else(|| name.into());
            slim(&mut schema);
            ToolSpec { name: name.into(), description, schema }
        })
        .collect()
}
