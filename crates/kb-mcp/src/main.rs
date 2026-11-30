//! `kb-mcp <知识库文件夹>`：stdio 上的 MCP 服务器，给 Claude Code 等客户端用和 AI 完全相同的工具。
//! 日志只能写 stderr：stdout 是协议通道。程序开着这个库时调用转发给程序；没开时本进程开库，程序启动时让给它（kb-bridge）。

use std::{path::Path, process::ExitCode, sync::Arc};

use kb_bridge::Link;
use kb_command::{ENV_TURN, ENV_TURN_DENY};
use kb_mcp::{AppTurn, Server};
use rmcp::{transport::stdio, ServiceExt};

async fn run() -> Result<(), String> {
    let dir = std::env::args().nth(1).ok_or("用法：kb-mcp <知识库文件夹>")?;
    let dir = Path::new(&dir).to_path_buf();
    // 库要到第一次调用才开（或转发）：程序开着时 kb-mcp 根本不碰库。
    let folder = dir.clone();
    let link = Arc::new(Link::new(&dir, true, move |vault| kb_retrieval::attach(vault.clone(), &folder))?);
    let turn = std::env::var(ENV_TURN).ok().map(|token| {
        let deny = std::env::var(ENV_TURN_DENY).unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(String::from).collect();
        AppTurn { token, deny }
    });
    let running = Server::new(link, turn)?.serve(stdio()).await.map_err(|e| e.to_string())?;
    running.waiting().await.map_err(|e| e.to_string())?;
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
