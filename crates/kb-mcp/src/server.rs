//! MCP 工具层：工具 = 命令注册表里的命令（和 AI 同一个生成入口 `kb_command::tool_specs`）加一个只读的 `board_summary`。
//! 每次调用都以 `actor = mcp` 走命令层，所以进操作日志、能撤销；失败（含版本冲突）原样作为工具结果文字返回，
//! 客户端重新读再改即可，不当成协议错误。

use std::sync::Arc;

use kb_command::{board_summary, decode, describe, id_param, shorten, tool_call, tool_specs, Ctx, Engine, ToolSpec};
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
use serde_json::{json, Map, Value};

const BOARD_SUMMARY: &str = "board_summary";
/// 白板概要的条数上限（超出的概要里会说还有多少）。
const SUMMARY_MAX_ITEMS: usize = 200;
/// 聊天会话是 AI 对话自己的存档，不当外部工具暴露。只归用户的命令不在这里列，`tool_specs` 和命令层读命令自己的标记。
const EXCLUDE: [&str; 2] = ["chat_session", "chat_append"];

#[derive(Clone)]
pub struct Server {
    engine: Arc<Engine>,
    tools: Arc<Vec<Tool>>,
    /// 每次调用的 `Ctx::deny`：和工具表同一份名单，batch 里也绕不过。
    deny: Arc<Vec<String>>,
}

/// board_summary 的参数；`region` 标成装 id 的，`#n` 才会换回长 id。
fn board_summary_schema() -> Value {
    json!({ "type": "object", "properties": { "region": id_param("白板名字或 id；不填就是最新建的那块") }, "required": [] })
}

fn tool(spec: ToolSpec) -> Tool {
    let schema = spec.schema.as_object().cloned().unwrap_or_default();
    Tool::new(spec.name, spec.description, schema)
}

impl Server {
    pub fn new(engine: Arc<Engine>) -> Result<Server, String> {
        let deny: Vec<String> = EXCLUDE.iter().map(|s| s.to_string()).collect();
        let mut specs = tool_specs(&deny);
        specs.push(ToolSpec {
            name: BOARD_SUMMARY.into(),
            description: describe(BOARD_SUMMARY)?,
            schema: board_summary_schema(),
        });
        Ok(Server { engine, tools: Arc::new(specs.into_iter().map(tool).collect()), deny: Arc::new(deny) })
    }

    /// 同步执行一次调用（SQLite 是阻塞的，调用方放进 spawn_blocking）。`Err` 是给客户端看的失败文字。
    fn run(&self, name: &str, args: Map<String, Value>) -> Result<String, String> {
        let mut args = Value::Object(args);
        if name == BOARD_SUMMARY {
            decode(&board_summary_schema(), &mut args, self.engine.store())?;
            let text = board_summary(&self.engine.store().snapshot(), self.engine.settings(), args["region"].as_str(), SUMMARY_MAX_ITEMS)?;
            return shorten(&text, self.engine.store());
        }
        tool_call(&self.engine, name, args, &Ctx { deny: self.deny.to_vec(), ..Ctx::new(Actor::Mcp) }).map(|out| out.text)
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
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
