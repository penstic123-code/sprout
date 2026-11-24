//! AI 的工具定义：命令注册表生成的那一套（kb_command::tool_specs，和 MCP 共用）加一个不是命令的 `embed`。

use kb_command::{describe, tool_specs, Engine};
use serde_json::json;

use crate::{provider::ToolDef, settings::AiSettings};

pub const EMBED: &str = "embed";

/// 命令注册表里除去不交给模型的命令，加上 `embed`。
pub fn defs(engine: &Engine, ai: &AiSettings) -> Result<Vec<ToolDef>, String> {
    let mut out = tool_specs(engine, &ai.tools_exclude)?;
    out.push(ToolDef {
        name: EMBED.into(),
        description: describe(EMBED)?,
        schema: json!({ "type": "object", "properties": { "canvas_id": { "type": "string", "description": "region id or name" } }, "required": ["canvas_id"] }),
    });
    Ok(out)
}
