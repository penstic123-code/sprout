//! 聊天走用户本机装的 Claude Code（design/chat-ai.md「本机 Claude Code」）：用它自己的登录，软件不碰任何密钥。
//! 工具循环是 CLI 自己跑的，所以它不是 `ModelProvider`，而是和 API 工具循环并列的另一条循环：之前（写用户消息、附白板概要）
//! 和之后（当场建议、整轮一次撤销）都走会话循环原样的代码；这里只管起进程、把它的流变成同样的事件和消息。
//! 它能做的只有知识库工具：内置工具全关、只连我们写给它的那一个 kb-mcp、不读任何用户/项目配置、工作目录是空的。
//! 写库经 kb-mcp 回到本进程，身份和限制由这一轮的凭据定（kb-command grant.rs），和软件内 AI 完全一样。
//!
//! 续聊：CLI 把它那份对话存在它自己的目录里（`~/.claude/projects/<按工作目录分>/<会话 id>.jsonl`），我们只在回答里记下会话 id。

use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::RecvTimeoutError,
    },
    time::{Duration, Instant},
};

use kb_command::{Ctx, Done, TurnGrant, ENV_TURN, ENV_TURN_DENY};
use kb_domain::{Actor, Block, Id, Message, Role};
use serde_json::{json, Value};

use crate::{
    event::{SessionEvent, Status},
    session::{component_card, component_event, Chat},
    settings::{Settings, Task},
};

mod process;
mod stream;
mod text;
#[cfg(test)]
mod tests;

pub(crate) use text::Text;
use stream::{Event, Parser, SERVER};

/// 等输出时隔这么久醒来看一眼取消和总时限（只是醒来的间隔，不限制等多久）。
const WAKE: Duration = Duration::from_millis(100);

pub(crate) struct ClaudeCode {
    vault: PathBuf,
    /// 知识库工具的服务程序：和本程序放在一起。
    mcp: PathBuf,
    /// 设置里写的 CLI 路径；空 = 自己找。
    command: String,
    pub(crate) model: String,
    timeout: Duration,
    /// 接着上一轮的 CLI 会话续聊。聊天要；每日整理不要（每一步只看自己的开场白，不背昨天和上一步的上下文）。
    resumable: bool,
}

/// 上一轮是走本机 CLI 的就接着它那个会话：返回（CLI 的会话 id，那个会话开始前的最后一条消息序号）。
/// 上一轮走了别的接法、或失败得没留下 id，就从头开一个（CLI 那边看不到更早的话）。
pub(crate) fn resume(history: &[Message]) -> Option<(String, u64)> {
    let said = |m: &&Message| !(m.role == Role::User && m.blocks.iter().any(|b| matches!(b, Block::Text { .. })));
    history.iter().rev().take_while(said).flat_map(|m| &m.blocks).find_map(|b| match b {
        Block::ClaudeSession { session, since } => Some((session.clone(), *since)),
        _ => None,
    })
}

/// 临时文件放的地方；工作目录固定在它下面的 cwd（CLI 按它归档会话），里面什么都不放。
fn home() -> PathBuf {
    std::env::temp_dir().join("knowledge-engine-claude")
}

fn cwd() -> std::io::Result<PathBuf> {
    let cwd = home().join("cwd");
    std::fs::create_dir_all(&cwd).map(|()| cwd)
}

/// 这一轮临时用的两个文件；丢掉时删。
struct Files(PathBuf, PathBuf);

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let _ = std::fs::remove_file(&self.1);
    }
}

/// 正在收的一组：一段回答（文字、工具调用）和它那些调用的结果，凑齐了按 API 那条路同样的样子写进会话。
#[derive(Default)]
struct Group {
    shown: Vec<Block>,
    results: Vec<Block>,
    /// 只收到增量、还没收齐的文字（中途停下时靠它不丢话）。
    partial: String,
}

impl Group {
    fn answered(&self, call: &str) -> bool {
        self.results.iter().any(|r| matches!(r, Block::ToolResult { id, .. } if id == call))
    }

    /// 调用都有结果了：下一段回答来时可以先把这一组写掉。
    fn complete(&self) -> bool {
        !self.results.is_empty() && self.shown.iter().all(|b| !matches!(b, Block::ToolUse { id, .. } if !self.answered(id)))
    }

    fn write(&mut self, chat: &Chat, session: Id, mark: Option<Block>) -> Result<(), String> {
        // 没等到结果的调用不能留在历史里（换回 API 接法时接口会拒绝）。
        let mut shown = std::mem::take(&mut self.shown);
        shown.retain(|b| !matches!(b, Block::ToolUse { id, .. } if !self.answered(id)));
        let results = std::mem::take(&mut self.results);
        shown.extend(mark);
        if shown.is_empty() {
            return Ok(());
        }
        let mut messages = vec![(Role::Assistant, &shown[..])];
        if !results.is_empty() {
            messages.push((Role::User, &results[..]));
        }
        chat.append(session, &messages, Actor::Ai)
    }

    fn take(&mut self, event: Event, grant: &TurnGrant, emit: &mut dyn FnMut(SessionEvent)) {
        match event {
            Event::Delta(t) => {
                self.partial.push_str(&t);
                emit(SessionEvent::Text(t));
            }
            Event::Blocks(blocks) => {
                for b in blocks {
                    match &b {
                        Block::Text { .. } => self.partial.clear(),
                        Block::ToolUse { id, name, input } => emit(SessionEvent::ToolCall { id: id.clone(), name: name.clone(), input: input.clone() }),
                        _ => {}
                    }
                    self.shown.push(b);
                }
            }
            Event::Results(results) => {
                for r in results {
                    let Block::ToolResult { id, output, is_error } = &r else { continue };
                    emit(SessionEvent::ToolResult { id: id.clone(), output: output.clone(), is_error: *is_error });
                    let call = self.shown.iter().position(|b| matches!(b, Block::ToolUse { id: c, .. } if c == id));
                    if let (false, Some(at)) = (*is_error, call)
                        && let Block::ToolUse { name, input, .. } = &self.shown[at]
                        && let Some(raw) = serde_json::from_str::<Value>(input).ok().and_then(|args| grant.claim(name, &args))
                        && let Some(card) = component_card(name, &raw)
                    {
                        emit(component_event(card.clone()));
                        self.shown.insert(at + 1, card);
                    }
                    self.results.push(r);
                }
            }
            Event::Init { .. } | Event::Usage(_) | Event::End { .. } => {}
        }
    }
}

impl ClaudeCode {
    /// 不带工具的问答用的 provider（`task` 定模型）。
    pub(crate) fn text(vault: &Path, settings: &Settings, task: Task) -> Result<Text, String> {
        Ok(Text::new(ClaudeCode::new(vault, settings, task, false)?, settings.ai.claude_code.command.clone()))
    }

    pub(crate) fn resumable(&self) -> bool {
        self.resumable
    }

    /// 本机 Claude Code 能不能用：找得到 CLI 和 kb-mcp（聊天和整理共用这一个判断）。
    pub(crate) fn ready(settings: &Settings) -> bool {
        let mcp = std::env::current_exe().ok().map(|e| e.with_file_name("kb-mcp.exe"));
        process::find(&settings.ai.claude_code.command).is_some() && mcp.is_some_and(|m| m.is_file())
    }

    /// `task` 决定用设置里哪一种任务的模型（聊天 / 整理第 ① 步 / 第 ② 步）。
    pub(crate) fn new(vault: &Path, settings: &Settings, task: Task, resumable: bool) -> Result<ClaudeCode, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Ok(ClaudeCode {
            vault: std::path::absolute(vault).map_err(|e| e.to_string())?,
            mcp: exe.with_file_name("kb-mcp.exe"),
            command: settings.ai.claude_code.command.clone(),
            model: settings.claude.task(task).model.clone(),
            timeout: Duration::from_secs(settings.ai.claude_code.timeout_secs),
            resumable,
        })
    }

    /// 起这一轮的 CLI 命令。系统提示整个换成软件内聊天那一份（聊天几条 + 操作指南）：CLI 自带的提示讲的是写代码、读文件，
    /// 那些工具这里全关了；kb-mcp 带着令牌时不再发指南，所以只有一份。
    fn command(&self, exe: &Path, grant: &TurnGrant, system: &str, deny: &[String], resume: Option<&str>) -> Result<(Command, Files), String> {
        let io = |e: std::io::Error| format!("准备本机 Claude Code 的临时文件失败：{e}");
        // 工作目录固定（CLI 按它归档会话，换了就续不上），里面什么都不放；两个配置文件放在它外面。
        let (home, cwd) = (home(), cwd().map_err(io)?);
        let files = Files(home.join(format!("{}.mcp.json", grant.token)), home.join(format!("{}.system.md", grant.token)));
        let server = json!({ "type": "stdio", "command": self.mcp, "args": [self.vault], "env": { ENV_TURN: grant.token, ENV_TURN_DENY: deny.join(",") } });
        std::fs::write(&files.0, json!({ "mcpServers": { SERVER: server } }).to_string()).map_err(io)?;
        std::fs::write(&files.1, system).map_err(io)?;
        let mut c = self.base(exe, &cwd, &files.1);
        c.arg("--mcp-config").arg(&files.0).args(["--allowedTools", "mcp__knowledge"]);
        if let Some(id) = resume {
            c.args(["--resume", id]);
        }
        Ok((c, files))
    }

    /// 两种用法共有的命令行：内置工具全关、不读用户/项目配置、只认我们给的 MCP 配置（不给就一个都没有）、系统提示整个换掉。
    fn base(&self, exe: &Path, cwd: &Path, system_file: &Path) -> Command {
        let mut c = Command::new(exe);
        c.current_dir(cwd).args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]);
        c.args(["--strict-mcp-config", "--tools", "", "--setting-sources", "", "--disable-slash-commands"]);
        c.arg("--system-prompt-file").arg(system_file).args(["--model", &self.model]);
        c
    }

    /// 跑一轮。用户那条消息已经写进会话；`done_ops`、`created` 交回给会话循环做一次撤销和当场建议。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn turn(&self, chat: &Chat, session: Id, resume: Option<(String, u64)>, since: u64, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent), done: &mut Vec<Done>) -> Result<Status, String> {
        let Some(exe) = process::find(&self.command) else { return Ok(Status::NoCli) };
        if !self.mcp.is_file() {
            return Ok(Status::Failed(format!("缺少 {}", self.mcp.display())));
        }
        let last = chat.engine.store().messages(session).map_err(|e| e.to_string())?.pop().ok_or("会话是空的")?;
        let said: Vec<&str> = last.blocks.iter().filter_map(|b| match b {
            Block::Context { text } | Block::Text { text } | Block::Picks { text, .. } => Some(text.as_str()),
            _ => None,
        }).collect();
        let ctx = Ctx { session: Some(session.to_string()), model: Some(self.model.clone()), deny: chat.deny.clone(), ..Ctx::new(Actor::Ai) };
        let grant = chat.engine.grant(ctx, chat.ai.max_tool_calls, chat.ai.hold.clone());
        let (command, _files) = self.command(&exe, &grant, &chat.system, &chat.ai.tools_exclude, resume.as_ref().map(|r| r.0.as_str()))?;
        let running = match process::spawn(command, said.join("\n\n")) {
            Ok(r) => r,
            Err(e) => return Ok(Status::Failed(format!("起不了 Claude Code：{e}"))),
        };

        let deadline = Instant::now() + self.timeout;
        let (mut parser, mut group) = (Parser::default(), Group::default());
        let (mut cli_session, mut model, mut answered) = (None, self.model.clone(), false);
        // None = 进程没说完最后一行就没了。
        let ended = 'turn: loop {
            if cancel.load(Ordering::Relaxed) {
                break Some(Status::Cancelled);
            }
            if Instant::now() >= deadline {
                break Some(Status::Timeout);
            }
            let line = match running.lines.recv_timeout(WAKE) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break None,
            };
            for event in parser.line(&line) {
                match event {
                    Event::Init { session: id, model: m, connected } => {
                        (cli_session, model) = (Some(id), m);
                        if !connected {
                            break 'turn Some(Status::Failed("知识库工具没接上".into()));
                        }
                    }
                    Event::Usage(tokens) => chat.record(session, Task::Chat, &model, tokens),
                    Event::End { failed } => break 'turn Some(failed.unwrap_or(Status::Finished)),
                    event => {
                        // 这里不能直接 `?` 出去：已经写进库的改动要照常交回去进撤销历史。
                        if matches!(event, Event::Blocks(_)) && group.complete() && let Err(e) = group.write(chat, session, None) {
                            break 'turn Some(Status::Failed(e));
                        }
                        answered |= matches!(event, Event::Blocks(_) | Event::Delta(_));
                        group.take(event, &grant, emit);
                    }
                }
            }
        };
        let stderr = running.stop();
        // 先停进程再作废凭据：作废时会等正在写的那一下写完，之后这一轮的改动就是定数了。
        let (calls, over) = grant.close();
        *done = calls;
        chat.hold_all(grant.take_held());
        let status = match ended {
            Some(Status::Finished) if over => Status::ToolLimit,
            Some(status) => status,
            None => {
                let tail: Vec<char> = stderr.trim().chars().rev().take(300).collect();
                stream::failure(None, false, &tail.into_iter().rev().collect::<String>())
            }
        };
        if !group.partial.is_empty() {
            let text = std::mem::take(&mut group.partial);
            group.shown.push(Block::Text { text });
        }
        // 记不记它的会话 id：说上了话、或本来就是续聊（没登录、额度用完时那个会话还在）才记。
        // 认不出的失败不记，下一句从头开一个：续聊本身坏了也能自己好，不用重试。
        let mark = cli_session.filter(|_| !matches!(status, Status::Failed(_)) && (answered || resume.is_some()));
        group.write(chat, session, mark.map(|id| Block::ClaudeSession { session: id, since: resume.map_or(since, |r| r.1) }))?;
        Ok(status)
    }
}
