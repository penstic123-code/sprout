//! 本机 Antigravity CLI（`agy`）的命令行和输出格式（design/chat-ai.md「本机 CLI」）。
//! 走非交互流式模式 `agy --print= --input-format stream-json --output-format stream-json`，
//! 话从标准输入进，直接用用户已登录的 Antigravity 订阅额度；系统提示写入空工作目录下的 `GEMINI.md`。

use std::{path::Path, process::Command};

use crate::local::{Files, Launch, LocalCli};

mod stream;
#[cfg(test)]
mod tests;

pub(crate) use stream::Parser;

/// agy 把 `--print -` 当成字面提示词。用流式输入，每条完整消息占一行。
pub(crate) fn message(text: &str) -> String {
    let line = serde_json::json!({"event":"user","message":{"role":"user","content":text}});
    format!("{line}\n")
}

/// 本机检测 `agy` 是否已登录（不联网、毫秒级）：看 `~/.gemini/antigravity-cli/jetski_state.pbtxt` 或 `~/.gemini/antigravity/antigravity_state.pbtxt`。
pub(crate) fn logged_in() -> bool {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return false;
    };
    let g = Path::new(&home).join(".gemini");
    [
        g.join("antigravity-cli").join("jetski_state.pbtxt"),
        g.join("antigravity").join("antigravity_state.pbtxt"),
    ]
    .into_iter()
    .any(|p| std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0))
}

pub(crate) fn command(cli: &LocalCli, exe: &Path, l: &Launch, _home: &Path, files: &mut Files) -> Result<Command, String> {
    let sys = std::fs::read_to_string(l.system).unwrap_or_default();
    let rules = if l.tools.is_some() {
        format!(
            "{sys}\n\n# Important\nYou are running inside Sprout whiteboard. Use only the `sprout` MCP server tools (`call_mcp_tool` with `ServerName: \"sprout\"`) to read or modify notes and boards. Do not run shell commands or edit unrelated files.\n"
        )
    } else {
        format!("{sys}\n\n# Important\nAnswer directly in plain text without calling any tools.\n")
    };
    files.write(l.cwd.join("GEMINI.md"), &rules)?;

    let mut c = Command::new(exe);
    c.current_dir(l.cwd).args([
        "--print=",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--disable-slash-commands",
        "--dangerously-skip-permissions",
    ]);
    if !cli.model.is_empty() {
        c.args(["--model", &cli.model]);
    }
    c.args(&cli.args);
    if let Some(id) = l.resume {
        c.args(["--resume", id]);
    }
    Ok(c)
}
