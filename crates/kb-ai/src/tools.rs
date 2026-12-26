//! AI 的工具定义：命令注册表生成的那一套（kb_command::tool_specs，和 MCP 共用）加两个不是命令的 `embed`、`demo_step`。

use kb_command::{describe, id_param, tool_specs};
use serde_json::{json, Value};

use crate::{provider::ToolDef, settings::AiSettings};

pub const EMBED: &str = "embed";
pub const DEMO_STEP: &str = "demo_step";

/// embed 的参数；`canvas_id` 标成装 id 的，模型写的 `#n` 才会换回长 id。
pub fn embed_schema() -> Value {
    json!({ "type": "object", "properties": { "canvas_id": id_param("region id or name") }, "required": ["canvas_id"] })
}

/// demo_step 的参数（design/ai-demo.md「做法」）：cards 装 id，模型写的 `#n` 换回长 id。
pub fn demo_step_schema() -> Value {
    json!({ "type": "object", "properties": {
        "title": { "type": "string", "description": "这一步的标题，几个字" },
        "cards": { "type": "array", "items": id_param("card id") },
        "total": { "type": "integer", "description": "这次演示一共几步（第一步时写）" },
        "board": { "type": "string", "description": "演示板的名字（只在开新板时用）" }
    }, "required": ["title", "cards"] })
}

/// 命令注册表里除去只归用户的和不交给模型的命令，加上 `embed`、`demo_step`（去掉内部标记再给模型）。
pub fn defs(ai: &AiSettings) -> Result<Vec<ToolDef>, String> {
    let mut out = tool_specs(&ai.tools_exclude);
    for (name, mut schema) in [(EMBED, embed_schema()), (DEMO_STEP, demo_step_schema())] {
        kb_command::slim(&mut schema);
        out.push(ToolDef { name: name.into(), description: describe(name)?, schema });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(ai: &AiSettings) -> Vec<String> {
        defs(ai).unwrap().into_iter().map(|d| d.name).collect()
    }

    /// 聊天能用 similar 和 organize、不能用 suggest；整理的会话不能再叫起整理（organize.md、chat-ai.md）。
    #[test]
    fn chat_tools_have_similar_and_organize_but_not_suggest_and_organize_session_has_no_organize() {
        let s = crate::Settings::load(None).unwrap();
        let chat = names(&s.ai);
        assert!(chat.contains(&"similar".to_string()) && chat.contains(&"organize".to_string()));
        assert!(!chat.contains(&"suggest".to_string()));
        let organize = names(&AiSettings { tools_exclude: s.organize.tools_exclude.clone(), ..s.ai.clone() });
        assert!(organize.contains(&"similar".to_string()) && organize.contains(&"suggest".to_string()));
        assert!(!organize.contains(&"organize".to_string()));
    }

    /// 发给模型的工具定义里不能残留内部 schema 标记（Gemini OpenAI 兼容接口会拒掉未知键）。
    #[test]
    fn defs_strip_internal_schema_markers() {
        let s = crate::Settings::load(None).unwrap();
        let tools = defs(&s.ai).unwrap();
        let json = serde_json::to_string(&tools.iter().map(|d| &d.schema).collect::<Vec<_>>()).unwrap();
        assert!(!json.contains("x-kb-"), "found x-kb- marker in tool schemas");
        assert!(!json.contains("x-id"), "found x-id marker in tool schemas");
        assert!(!json.contains("x-command-args"), "found x-command-args marker in tool schemas");
    }
}
