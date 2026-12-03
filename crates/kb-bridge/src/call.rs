//! 管道上说的话，和主人怎么回答一次转发来的调用。直接开库的路（自己就是主人）也走这里的 `answer`，
//! 所以 CLI / MCP 不管是不是转发，结果都出自同一段代码，一字不差。

use kb_command::{decode, id_param, tool_call, Ctx, Engine};
use kb_domain::Actor;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::view::{self, View};

/// MCP 多出来的只读工具（不是命令）：白板的文字概要。在主人那边读快照，所以也要能转发。
pub const BOARD_SUMMARY: &str = "board_summary";
/// `kb <库> here`：用户正在看什么，给 AI 客户端的发话钩子用。不是命令，也不进 MCP 工具表。
pub const HERE: &str = "here";
/// MCP 不能用的命令：聊天会话是 AI 对话自己的存档，不当外部工具暴露；整理由用户在聊天里叫起，外部工具不碰；删除只给有一轮一撤销的聊天 AI（design/commands.md 4.3）。名单归主人，管道那头说什么都不算；kb-mcp 也按它排工具表。
pub const MCP_DENY: [&str; 4] = ["chat_session", "chat_append", "delete", "organize"];

/// board_summary 的参数；`region` 标成装 id 的，`#n` 才会换回长 id。
pub fn board_summary_schema() -> Value {
    json!({ "type": "object", "properties": { "region": id_param("白板名或 id；子白板填框实例 id 或标题；不填是用户正在看的那块") }, "required": [] })
}

/// 发给主人的一句。
#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Msg {
    Call(Call),
    /// 程序启动时对正开着库的 kb-mcp 说：把库让给我。程序自己收到这句一律不让。
    Yield,
}

/// 一次命令调用：和 `Engine::exec` 同一层（名字 + JSON 参数 + 身份）。
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Call {
    pub name: String,
    pub args: Value,
    /// 只收 mcp、cli：管道那头说自己是 user 也不认（只归用户的命令不能这样绕过去）。
    pub actor: Actor,
    /// true = 回给模型看的文字（MCP，`tool_call` 排好的，`#n` 换回长 id）；false = 原样的 JSON（CLI）。
    pub text: bool,
    /// 软件内对话起的 kb-mcp 带着的令牌（kb-command grant.rs）：身份、禁用名单、会话由主人按它查，这里只是出示。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<String>,
}

/// 主人的回答：回给调用方的（文字或 JSON，失败是给人看的一句话），和这次写入的操作 id（程序把它记进撤销历史）。
pub struct Answer {
    pub reply: Result<Value, String>,
    pub op: Option<String>,
}

/// 在主人这边执行一次调用。
/// `view`：主人是开着的软件时，用户此刻在看什么；别的主人给 None。
pub fn answer(engine: &Engine, call: &Call, view: Option<&View>) -> Answer {
    if !matches!(call.actor, Actor::Mcp | Actor::Cli) {
        return Answer { reply: Err(format!("管道只接 mcp、cli 的调用，不接 {:?}", call.actor)), op: None };
    }
    let deny = if call.actor == Actor::Mcp { MCP_DENY.iter().map(|s| s.to_string()).collect() } else { Vec::new() };
    let ctx = Ctx { deny, ..Ctx::new(call.actor) };
    let op = |raw: &Value| raw["op"].as_str().map(String::from);
    // 带令牌的只认还开着的凭据；那一轮结束后连读也不给。
    let grant = match call.turn.as_deref().map(|token| engine.granted(token)) {
        Some(None) => return Answer { reply: Err("这一轮对话已经结束".into()), op: None },
        found => found.flatten(),
    };
    let done = if call.name == BOARD_SUMMARY {
        summary(engine, view, call.args.clone()).map(|t| (None, Value::String(t)))
    } else if let Some(grant) = grant {
        // 写入记在凭据里，那一轮结束时整轮记成一次动作，所以这里不交 op 给主人单独记。
        grant.call(engine, &call.name, call.args.clone()).map(|out| (None, Value::String(out.text)))
    } else if call.name == HERE {
        view::here(engine, view).map(|t| (None, Value::String(t)))
    } else if call.text {
        tool_call(engine, &call.name, call.args.clone(), &ctx).map(|out| (op(&out.raw), Value::String(out.text)))
    } else {
        // 命令行也认 `#n`：和 `tool_call` 同一个 `decode`；结果照旧是原样 JSON。
        let mut args = call.args.clone();
        engine
            .schema(&call.name)
            .map_err(|e| e.to_string())
            .and_then(|schema| decode(&schema, &mut args, engine.store()))
            .and_then(|()| engine.exec(&call.name, args, &ctx).map_err(|e| e.to_string()))
            .map(|v| (op(&v), v))
    };
    match done {
        Ok((op, reply)) => Answer { reply: Ok(reply), op },
        Err(e) => Answer { reply: Err(e), op: None },
    }
}

fn summary(engine: &Engine, view: Option<&View>, mut args: Value) -> Result<String, String> {
    decode(&board_summary_schema(), &mut args, engine.store())?;
    view::summary(engine, view, args["region"].as_str())
}
