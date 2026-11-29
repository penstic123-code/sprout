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
}

fn tool(spec: ToolSpec) -> Tool {
    let schema = spec.schema.as_object().cloned().unwrap_or_default();
    Tool::new(spec.name, spec.description, schema)
}

impl Server {
    pub fn new(link: Arc<Link>) -> Result<Server, String> {
        let mut specs = tool_specs(&MCP_DENY.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        let mut schema = board_summary_schema();
        slim(&mut schema);
        specs.push(ToolSpec { name: BOARD_SUMMARY.into(), description: describe(BOARD_SUMMARY)?, schema });
        Ok(Server { link, tools: Arc::new(specs.into_iter().map(tool).collect()) })
    }

    /// 同步执行一次调用（SQLite 和管道都是阻塞的，调用方放进 spawn_blocking）。`Err` 是给客户端看的失败文字。
    fn run(&self, name: &str, args: Map<String, Value>) -> Result<String, String> {
        let call = Call { name: name.into(), args: Value::Object(args), actor: Actor::Mcp, text: true };
        match self.link.call(&call)? {
            Value::String(text) => Ok(text),
            other => Ok(other.to_string()),
        }
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(GUIDE)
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
