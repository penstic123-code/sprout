//! 本机 Codex 的命令行和输出格式（design/chat-ai.md「本机 CLI」）。起进程、读流、落库都在 local/，两种 CLI 共用。
//! 走它的非交互模式 `codex exec --json`，话从标准输入进（`-`）。知识库工具和系统提示都用这一次命令行上的 `-c` 覆盖给它，
//! 并且 `--ignore-user-config`：不读也不改用户自己的 `~/.codex/config.toml`（登录仍是它自己的）。
//! 内置能力（终端、联网、插件……）由设置里的 `[ai.codex] args` 关掉；沙箱只读；知识库工具预先放行（exec 模式没人点"允许"）。
//! 续聊：不加 `--ephemeral` 时 Codex 把对话存在 `~/.codex/sessions/` 下，下一句 `exec resume <id>`；整理和不带工具的问答加，不留档。

use std::{path::Path, process::Command};

use kb_command::{ENV_TURN, ENV_TURN_DENY};

use crate::local::{Launch, LocalCli, SERVER};

mod stream;
#[cfg(test)]
mod tests;

pub(crate) use stream::Parser;

pub(crate) fn command(cli: &LocalCli, exe: &Path, l: &Launch) -> Command {
    let mut c = Command::new(exe);
    c.current_dir(l.cwd).args(["exec", "--json", "--skip-git-repo-check", "--ignore-user-config", "--ignore-rules", "-s", "read-only", "-C"]).arg(l.cwd);
    c.arg("-c").arg(format!("model_instructions_file={}", lit(&l.system.to_string_lossy())));
    if !cli.model.is_empty() {
        c.args(["-m", &cli.model]);
    }
    if !cli.effort.is_empty() {
        c.arg("-c").arg(format!("model_reasoning_effort={}", lit(&cli.effort)));
    }
    c.args(&cli.args);
    if let Some(t) = &l.tools {
        let key = |k: &str| format!("mcp_servers.{SERVER}.{k}");
        c.arg("-c").arg(format!("{}={}", key("command"), lit(&t.mcp.to_string_lossy())));
        c.arg("-c").arg(format!("{}=[{}]", key("args"), lit(&t.vault.to_string_lossy())));
        c.arg("-c").arg(format!("{}={{{ENV_TURN}={},{ENV_TURN_DENY}={}}}", key("env"), lit(t.token), lit(&t.deny)));
        c.arg("-c").arg(format!("{}='approve'", key("default_tools_approval_mode")));
    }
    if !cli.resumable {
        c.arg("--ephemeral");
    }
    if let Some(id) = l.resume {
        c.args(["resume", id]);
    }
    c.arg("-");
    c
}

/// TOML 字符串：优先单引号的字面写法（经 npm 装的 codex.cmd 会过一道 cmd，双引号容易出事）；含单引号才用双引号转义的写法。
fn lit(s: &str) -> String {
    if s.contains('\'') { toml::Value::String(s.into()).to_string() } else { format!("'{s}'") }
}
