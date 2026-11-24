//! `kb-mcp <知识库文件夹>`：stdio 上的 MCP 服务器，给 Claude Code 等客户端用和 AI 完全相同的工具。
//! 日志只能写 stderr：stdout 是协议通道。

use std::{path::Path, process::ExitCode, sync::Arc};

use kb_command::Engine;
use kb_mcp::Server;
use kb_store::Vault;
use rmcp::{transport::stdio, ServiceExt};

async fn run() -> Result<(), String> {
    let dir = std::env::args().nth(1).ok_or("用法：kb-mcp <知识库文件夹>")?;
    let dir = Path::new(&dir);
    let vault = Arc::new(Vault::open(dir).map_err(|e| e.to_string())?);
    vault.set_retriever(kb_retrieval::start(vault.clone(), kb_retrieval::Settings::load(dir)?));
    let engine = Arc::new(Engine::new(vault));
    let running = Server::new(engine)?.serve(stdio()).await.map_err(|e| e.to_string())?;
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
