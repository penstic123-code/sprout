//! MCP 工具层：工具 = 命令注册表里的命令（和 AI 同一个生成入口 `kb_command::tool_specs`）加一个只读的 `board_summary`。
//! 每次调用都以 `actor = mcp` 走命令层，所以进操作日志、能撤销；失败（含版本冲突）原样作为工具结果文字返回，
//! 客户端重新读再改即可，不当成协议错误。调用经 `kb_bridge::Link`：程序开着这个库就转发到程序里执行（界面马上看到），
//! 没开就本进程开库；两条路都是 `kb_bridge::answer`，工具表、禁用名单、actor 都一样。

use std::sync::Arc;

use kb_bridge::{board_summary_schema, Call, Link, BOARD_SUMMARY, MCP_DENY};
use kb_command::{describe, slim, tool_specs, ToolSpec};
use kb_domain::Actor;
use rmcp::{
    handler::server::ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ListToolsResult, PaginatedRequestParams,
        ServerCapabilities, ServerConfig, Tool,
    },
    service::RequestContext,
    ErrorData, RoleServer,
};
use serde_json::{Map, Value};

/// 给外部工具的操作指南：和软件里聊天的系统提示用同一份。
const GUIDE: &str = include_str!("../../../assets/prompts/guide.md");

#[derive(Clone)]
pub struct Server {
    link: Arc<Link>,
    tools: Arc<Vec<Tool>>,
    turn: Option<AppTurn>,
}

/// 软件里的对话起的 kb-mcp（环境变量见 kb-command grant.rs）。
#[derive(Clone)]
pub struct AppTurn {
    /// 每次调用出示给软件的令牌。
    pub token: String,
    /// 这一轮不交给模型的命令：和软件内 AI 同一份名单，工具表按它排（真正的禁用在软件那头）。
    pub deny: Vec<String>,
}

fn tool(spec: ToolSpec) -> Tool {
    let schema = spec.schema.as_object().cloned().unwrap_or_default();
    Tool::new(spec.name, spec.description, schema)
}

impl Server {
    /// `turn` = None：外部客户端自己连的；Some：软件内对话起的。
    pub fn new(link: Arc<Link>, turn: Option<AppTurn>) -> Result<Server, String> {
        let deny = turn.as_ref().map_or_else(|| MCP_DENY.iter().map(|s| s.to_string()).collect(), |t| t.deny.clone());
        let mut specs = tool_specs(&deny);
        let mut schema = board_summary_schema();
        slim(&mut schema);
        specs.push(ToolSpec { name: BOARD_SUMMARY.into(), description: describe(BOARD_SUMMARY)?, schema });
        Ok(Server { link, tools: Arc::new(specs.into_iter().map(tool).collect()), turn })
    }

    /// 同步执行一次调用（SQLite 和管道都是阻塞的，调用方放进 spawn_blocking）。`Err` 是给客户端看的失败文字。
    fn run(&self, name: &str, args: Map<String, Value>) -> Result<String, String> {
        let turn = self.turn.as_ref().map(|t| t.token.clone());
        let call = Call { name: name.into(), args: Value::Object(args), actor: Actor::Mcp, text: true, turn };
        match self.link.call(&call)? {
            Value::String(text) => Ok(text),
            other => Ok(other.to_string()),
        }
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        let config = ServerConfig::new(ServerCapabilities::builder().enable_tools().build());
        // 软件内对话的系统提示里已经有这份指南，不发第二遍。
        if self.turn.is_some() { config } else { config.with_instructions(GUIDE) }
    }

    async fn list_tools(&self, _: Option<PaginatedRequestParams>, _: RequestContext<RoleServer>) -> Result<ListToolsResult, ErrorData> {
        let mut out = ListToolsResult::default();
        out.tools = self.tools.to_vec();
        Ok(out)
    }

    async fn call_tool(&self, req: CallToolRequestParams, _: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        let this = self.clone();
        let name = req.name.to_string();
        let result = tokio::task::spawn_blocking(move || this.run(&name, req.arguments.unwrap_or_default()))
            .await
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(match result {
            Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
            Err(text) => CallToolResult::error(vec![ContentBlock::text(text)]),
        }
        .into())
    }
}
