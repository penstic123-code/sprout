//! 本机 Claude Code 的命令行和输出格式（design/chat-ai.md「本机 CLI」）。起进程、读流、落库都在 local/，两种 CLI 共用。
//! 只用它公开的命令行，不用 `--bare`（要密钥），不加任何放开权限的参数。
//! 续聊：CLI 把对话存在 `~/.claude/projects/<按工作目录分>/<会话 id>.jsonl`，由它自己管理。

use std::{path::Path, process::Command};

use kb_command::{ENV_TURN, ENV_TURN_DENY};
use serde_json::json;

use crate::local::{Files, Launch, LocalCli, SERVER};

mod stream;
#[cfg(test)]
mod tests;

pub(crate) use stream::Parser;

/// 常驻进程收的一轮用户的话（stream-json 输入的一行）。
pub(crate) fn message(text: &str) -> String {
    let line = json!({ "type": "user", "message": { "role": "user", "content": [{ "type": "text", "text": text }] }, "parent_tool_use_id": null });
    format!("{line}
")
}

/// 拼这一次的命令行：内置工具全关、不读用户/项目配置、只认我们给的 MCP 配置（不给就一个都没有）、系统提示整个换掉。
/// 接知识库工具时，MCP 配置写成本轮的临时文件，只放行这一个服务器的工具。
pub(crate) fn command(cli: &LocalCli, exe: &Path, l: &Launch, home: &Path, files: &mut Files) -> Result<Command, String> {
    let mut c = Command::new(exe);
    c.current_dir(l.cwd).args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]);
    // 常驻：话一轮一行 JSON 从标准输入进，每轮照样以 `result` 收尾，标准输入不关进程就不退（`message`）。
    if l.resident {
        c.args(["--input-format", "stream-json"]);
    }
    c.args(["--strict-mcp-config", "--tools", "", "--setting-sources", "", "--disable-slash-commands"]);
    c.arg("--system-prompt-file").arg(l.system).args(["--model", &cli.model]).args(&cli.args);
    if !cli.effort.is_empty() {
        c.args(["--effort", &cli.effort]);
    }
    if let Some(t) = &l.tools {
        let server = json!({ "type": "stdio", "command": t.mcp, "args": [t.vault], "env": { ENV_TURN: t.token, ENV_TURN_DENY: t.deny } });
        let config = files.write(home.join(format!("{}.mcp.json", t.token)), &json!({ "mcpServers": { SERVER: server } }).to_string())?;
        c.arg("--mcp-config").arg(config).args(["--allowedTools", &format!("mcp__{SERVER}")]);
    }
    // 不续聊的（整理、不带工具的问答）不在 CLI 的目录里留档，和 Codex 的 --ephemeral 同一个意思。
    if !cli.resumable {
        c.arg("--no-session-persistence");
    }
    if let Some(id) = l.resume {
        c.args(["--resume", id]);
    }
    Ok(c)
}
