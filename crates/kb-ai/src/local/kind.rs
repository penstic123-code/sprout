//! 两种本机 CLI 各自不同的那几样，集中在一张分派表里：叫什么、程序文件名和官方安装位置、设置在哪一节、用哪个模型、
//! 命令行怎么拼（claude_code::command / codex::command）、能不能常驻、话怎么写进去、输出怎么读（各自的 Parser）、怎么问"登录了吗"。
//! 加第三种 CLI = 这里每个 match 加一行，加一个和 codex/ 一样的小模块。

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use super::{process, Files, Launch, LocalCli, Parse};
use crate::{
    claude_code, codex, gemini_cli,
    settings::{CliSettings, Settings, Task},
};

/// "登录了吗"最多等这么久（两种 CLI 都是本机查一下，正常不到两秒）。
const LOGIN_WAIT: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Local {
    ClaudeCode,
    Codex,
    Gemini,
}

impl Local {
    pub const ALL: [Local; 3] = [Local::ClaudeCode, Local::Codex, Local::Gemini];
    pub const COUNT: usize = Self::ALL.len();

    /// 屏上的名字（状态条、出错时）。
    pub fn name(self) -> &'static str {
        match self {
            Local::ClaudeCode => "Claude Code",
            Local::Codex => "Codex",
            Local::Gemini => "Antigravity",
        }
    }

    /// settings.toml 里的写法，也是 `Block::CliSession.cli`。
    pub(crate) fn key(self) -> &'static str {
        match self {
            Local::ClaudeCode => "claude_code",
            Local::Codex => "codex",
            Local::Gemini => "gemini_cli",
        }
    }

    /// 临时目录下自己的文件夹（Claude Code 那个名字是早先定的，改了旧会话就续不上）。
    pub(crate) fn home(self) -> &'static str {
        match self {
            Local::ClaudeCode => "knowledge-engine-claude",
            Local::Codex => "knowledge-engine-codex",
            Local::Gemini => "knowledge-engine-gemini",
        }
    }

    pub(crate) fn settings(self, s: &Settings) -> &CliSettings {
        match self {
            Local::ClaudeCode => &s.ai.claude_code,
            Local::Codex => &s.ai.codex,
            Local::Gemini => &s.ai.gemini_cli,
        }
    }

    /// 这种任务交给 CLI 的模型：Claude Code 用 `[model.claude]` 各任务的，Codex / Gemini CLI 用各自节里的 `model`（空 = 它自己的默认）。
    pub(crate) fn model(self, s: &Settings, task: Task) -> String {
        match self {
            Local::ClaudeCode => s.claude.task(task).model.clone(),
            Local::Codex => s.ai.codex.model.clone(),
            Local::Gemini => s.ai.gemini_cli.model.clone(),
        }
    }

    /// 这种任务交给 CLI 的强度（空 = 不传，用它自己的默认）。
    pub(crate) fn effort(self, s: &Settings, task: Task) -> String {
        match self {
            Local::ClaudeCode => s.claude.task(task).effort.clone(),
            Local::Codex => s.ai.codex.effort.clone(),
            Local::Gemini => String::new(),
        }
    }

    /// 程序名（PATH 上找的、终端里敲的）。
    pub(crate) fn program(self) -> &'static str {
        match self {
            Local::ClaudeCode => "claude",
            Local::Codex => "codex",
            Local::Gemini => "agy",
        }
    }

    /// 设置里写了路径就用它；没写按 PATH 找，再看官方安装方式放的位置（Claude Code 的安装脚本、npm 全局目录）。
    pub(crate) fn find(self, configured: &str) -> Option<PathBuf> {
        process::find(configured, self.program())
    }

    /// 拼这一次的命令行（`home` 放临时文件）。
    pub(crate) fn command(self, cli: &LocalCli, exe: &Path, launch: &Launch, home: &Path, files: &mut Files) -> Result<Command, String> {
        match self {
            Local::ClaudeCode => claude_code::command(cli, exe, launch, home, files),
            Local::Codex => Ok(codex::command(cli, exe, launch)),
            Local::Gemini => gemini_cli::command(cli, exe, launch, home, files),
        }
    }

    /// 能不能常驻（一个进程多轮对话）：Claude Code 有 stream-json 输入；Codex 和 Gemini CLI 一次一问。
    pub(crate) fn resident(self) -> bool {
        match self {
            Local::ClaudeCode => true,
            Local::Codex | Local::Gemini => false,
        }
    }

    /// Antigravity 和常驻 Claude Code 各有自己的单行 JSON 格式。
    pub(crate) fn message(self, text: &str, resident: bool) -> String {
        match self {
            Local::ClaudeCode if resident => claude_code::message(text),
            Local::Gemini => gemini_cli::message(text),
            _ => text.to_string(),
        }
    }

    pub(crate) fn parser(self) -> Box<dyn Parse> {
        match self {
            Local::ClaudeCode => Box::<claude_code::Parser>::default(),
            Local::Codex => Box::<codex::Parser>::default(),
            Local::Gemini => Box::<gemini_cli::Parser>::default(),
        }
    }

    /// 找到了，并且它自己说已登录（`login` 子命令退出码 0；Antigravity CLI 走本机状态文件，不联网）。只在本机查，不联网、不花额度。
    pub(crate) fn logged_in(self, exe: &Path, s: &Settings) -> bool {
        let login = &self.settings(s).login;
        if login.is_empty() && self == Local::Gemini {
            return gemini_cli::logged_in();
        }
        let mut c = Command::new(exe);
        c.args(login);
        process::ok(c, LOGIN_WAIT)
    }
}
