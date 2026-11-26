//! AI 的工具定义：命令注册表生成的那一套（kb_command::tool_specs，和 MCP 共用）加一个不是命令的 `embed`。

use kb_command::{describe, id_param, tool_specs};
use serde_json::{json, Value};

use crate::{provider::ToolDef, settings::AiSettings};

pub const EMBED: &str = "embed";

/// embed 的参数；`canvas_id` 标成装 id 的，模型写的 `#n` 才会换回长 id。
pub fn embed_schema() -> Value {
    json!({ "type": "object", "properties": { "canvas_id": id_param("region id or name") }, "required": ["canvas_id"] })
}

/// 命令注册表里除去只归用户的和不交给模型的命令，加上 `embed`。
pub fn defs(ai: &AiSettings) -> Result<Vec<ToolDef>, String> {
    let mut out = tool_specs(&ai.tools_exclude);
    out.push(ToolDef {
        name: EMBED.into(),
        description: describe(EMBED)?,
        schema: embed_schema(),
    });
    Ok(out)
}
