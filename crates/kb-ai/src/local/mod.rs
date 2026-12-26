//! 聊天走用户本机装的 CLI（design/chat-ai.md「本机 CLI」）：Claude Code 或 Codex，用它们自己的登录，软件不碰任何密钥。
//! 工具循环是 CLI 自己跑的，所以它不是 `ModelProvider`，而是和 API 工具循环并列的另一条循环：之前（写用户消息、附白板概要）
//! 和之后（当场建议、整轮一次撤销）都走会话循环原样的代码；这里只管起进程、把它的流变成同样的事件和消息。
//! 两种 CLI 共用这里的一切（找程序、Windows Job、读流、取消和时限、落库、用量、续聊记号）；各自只管命令行怎么拼、
//! 输出怎么读（claude_code/、codex/，由 `Local` 分派）。
//! 它能做的只有知识库工具：内置工具全关、只连我们写给它的那一个 kb-mcp、不读用户自己的配置、工作目录是空的。
//! 写库经 kb-mcp 回到本进程，身份和限制由这一轮的凭据定（kb-command grant.rs），和软件内 AI 完全一样。
//!
//! 续聊：CLI 把它那份对话存在它自己的目录里，我们只在回答里记下是哪个 CLI、会话 id（`Block::CliSession`）。
//! 常驻：聊天的 Claude Code 说完一轮进程不退，下一句接着用（resident.rs）；其余（Codex、整理、不带工具的问答）一轮一个进程。

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::RecvTimeoutError,
    },
    time::{Duration, Instant},
};

use kb_command::{new_token, Ctx, Done, TurnGrant};
use kb_domain::{Actor, Block, Id, Message, Role};
use serde_json::Value;

use crate::{
    event::{SessionEvent, Status},
    session::{component_card, component_event, Chat},
    settings::{CliSettings, Settings, Task},
};

mod kind;
mod process;
pub(crate) use process::mcp_beside;
mod resident;
use resident::{Proc, Slot};
mod stream;
mod text;

pub use kind::Local;
pub(crate) use stream::{failure, plain, Event, Parse, SERVER};
pub(crate) use text::Text;

/// 等输出时隔这么久醒来看一眼取消和总时限（只是醒来的间隔，不限制等多久）。
const WAKE: Duration = Duration::from_millis(100);

/// 一种本机 CLI 跑一轮要的东西。
pub(crate) struct LocalCli {
    pub(crate) kind: Local,
    vault: PathBuf,
    /// 知识库工具的服务程序：和本程序放在一起。
    mcp: PathBuf,
    /// 设置里写的 CLI 路径；空 = 自己找。
    command: String,
    /// 交给 CLI 的模型；空 = 用它自己的默认（Codex 可以这样）。
    pub(crate) model: String,
    /// 交给 CLI 的强度；空 = 不传。
    pub(crate) effort: String,
    /// 设置里给这种 CLI 附加的命令行参数。
    pub(crate) args: Vec<String>,
    timeout: Duration,
    /// 接着上一轮的 CLI 会话续聊。聊天要；每日整理不要（每一步只看自己的开场白，不背昨天和上一步的上下文）。
    pub(crate) resumable: bool,
    /// 常驻进程放这里（只有 `resident()` 时用）；`LocalCli` 丢掉时随之结束。
    slot: Slot,
}

/// 起一次 CLI 要交给命令行拼法的东西（两种 CLI 的 `command` 都收这一份）。
pub(crate) struct Launch<'a> {
    /// 空的工作目录。
    pub cwd: &'a Path,
    /// 系统提示写在这个文件里（整个替换 CLI 自带的）。
    pub system: &'a Path,
    /// 接知识库工具（不带工具的问答是 None）。
    pub tools: Option<Tools<'a>>,
    /// 续这个 CLI 会话。
    pub resume: Option<&'a str>,
    /// 常驻：话一轮一行从标准输入进，进程说完一轮不退。
    pub resident: bool,
}

/// kb-mcp 怎么起：程序、知识库、这一轮的凭据令牌和禁用名单（经环境变量给它）。
pub(crate) struct Tools<'a> {
    pub mcp: &'a Path,
    pub vault: &'a Path,
    pub token: &'a str,
    pub deny: String,
}

/// 上一轮是走同一个本机 CLI 的就接着它那个会话：返回（CLI 的会话 id，那个会话开始前的最后一条消息序号）。
/// 上一轮走了别的接法（密钥、另一个 CLI）、或失败得没留下 id，就从头开一个（CLI 那边看不到更早的话）。
pub(crate) fn resume(history: &[Message], kind: Local) -> Option<(String, u64)> {
    let said = |m: &&Message| !(m.role == Role::User && m.blocks.iter().any(|b| matches!(b, Block::Text { .. })));
    history.iter().rev().take_while(said).flat_map(|m| &m.blocks).find_map(|b| match b {
        Block::CliSession { cli, session, since } if cli == kind.key() => Some((session.clone(), *since)),
        _ => None,
    })
}

/// 这一轮临时写的文件；丢掉时删。
#[derive(Default)]
pub(crate) struct Files(Vec<PathBuf>);

impl Files {
    pub(crate) fn write(&mut self, path: PathBuf, text: &str) -> Result<PathBuf, String> {
        std::fs::write(&path, text).map_err(|e| format!("准备本机 CLI 的临时文件失败：{e}"))?;
        self.0.push(path.clone());
        Ok(path)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        for f in &self.0 {
            let _ = std::fs::remove_file(f);
        }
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

impl LocalCli {
    /// `task` 决定用设置里哪一种任务的模型（聊天 / 整理第 ① 步 / 第 ② 步）；Codex 三种共用 `[ai.codex] model`。
    pub(crate) fn new(kind: Local, vault: &Path, settings: &Settings, task: Task, resumable: bool) -> Result<LocalCli, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let s: &CliSettings = kind.settings(settings);
        Ok(LocalCli {
            kind,
            vault: std::path::absolute(vault).map_err(|e| e.to_string())?,
            mcp: process::mcp_beside(&exe),
            command: s.command.clone(),
            model: kind.model(settings, task),
            effort: kind.effort(settings, task),
            args: s.args.clone(),
            timeout: Duration::from_secs(s.timeout_secs),
            resumable,
            slot: Slot::default(),
        })
    }

    /// 不带工具的问答用的 provider（`task` 定模型）。
    pub(crate) fn text(kind: Local, vault: &Path, settings: &Settings, task: Task) -> Result<Text, String> {
        Ok(Text::new(LocalCli::new(kind, vault, settings, task, false)?))
    }

    /// 用量和关系来源里记的模型名：CLI 自己定模型时记 CLI 的名字。
    pub(crate) fn label(&self) -> &str {
        if self.model.is_empty() { self.kind.key() } else { &self.model }
    }

    fn find(&self) -> Option<PathBuf> {
        self.kind.find(&self.command)
    }

    /// 临时文件放的地方；工作目录固定在它下面的 cwd（Claude Code 按它归档会话），里面什么都不放。
    fn home(&self) -> PathBuf {
        std::env::temp_dir().join(self.kind.home())
    }

    fn cwd(&self) -> Result<PathBuf, String> {
        let cwd = self.home().join("cwd");
        std::fs::create_dir_all(&cwd).map(|()| cwd).map_err(|e| format!("准备本机 CLI 的工作目录失败：{e}"))
    }

    /// 进程常驻、一轮一轮接着说：续聊的、CLI 支持的才这样（聊天的 Claude Code）。
    fn resident(&self) -> bool {
        self.resumable && self.kind.resident()
    }

    /// 起一个 CLI 进程。`deny` = Some 时接知识库工具（这一轮不交给模型的命令，逗号分隔），None 是不带工具的问答。
    /// 系统提示写进临时文件，整个替换 CLI 自带的。kb-mcp 的令牌这时定下，之后每轮以它开凭据。
    pub(crate) fn spawn(&self, exe: &Path, system: &str, deny: Option<String>, resume: Option<&str>) -> Result<Proc, String> {
        let key = new_token();
        let mut files = Files::default();
        let cwd = self.cwd()?;
        let system = files.write(self.home().join(format!("{key}.system.md")), system)?;
        let tools = deny.map(|deny| Tools { mcp: &self.mcp, vault: &self.vault, token: &key, deny });
        let launch = Launch { cwd: &cwd, system: &system, tools, resume, resident: self.resident() };
        let command = self.kind.command(self, exe, &launch, &self.home(), &mut files)?;
        let running = process::spawn(command).map_err(|e| format!("起不了 {}：{e}", self.kind.name()))?;
        Ok(Proc { running, key, conversation: resume.map(String::from), _files: files })
    }

    /// 聊天用的进程：系统提示和禁用名单是这个聊天的，所以常驻进程在一个 `Chat` 里一直对得上。
    fn launch(&self, chat: &Chat, exe: &Path, resume: Option<&str>) -> Result<Proc, String> {
        self.spawn(exe, &chat.system, Some(chat.ai.tools_exclude.join(",")), resume)
    }

    /// 预热：把接着 `resume` 那个 CLI 会话的常驻进程先起好，第一句话不用等 CLI 起来。已经放着对得上的就什么也不做。
    pub(crate) fn warm(&self, chat: &Chat, resume: Option<&str>) -> Result<(), String> {
        if !self.resident() {
            return Ok(());
        }
        let proc = match self.slot.take(resume) {
            Some(proc) => proc,
            None => self.launch(chat, &self.find().ok_or_else(|| Status::NoCli(self.kind).to_string())?, resume)?,
        };
        self.slot.put(proc);
        Ok(())
    }

    /// 跟进程说一轮：写进用户的话，读它的输出、看取消和总时限，直到这一轮说完。聊天一轮和不带工具的问答（text.rs）共用这一处。
    /// 每个事件交给 `on`，它返回 Some(状态) 就提前结束；`End` 由这里处理。
    /// 返回（结束状态，还能接着用的进程）：常驻的、正好说完一轮的才交回来，其余（取消、超时、叫停、一次性的）这里就结束掉。
    /// 进程没说完最后一行就没了：按它在标准错误里最后说的话归类（登录、额度、其余原样给用户看）。
    pub(crate) fn talk(&self, mut proc: Proc, input: &str, cancel: &AtomicBool, mut on: impl FnMut(Event) -> Option<Status>) -> (Status, Option<Proc>) {
        let resident = self.resident();
        proc.running.say(self.kind.message(input, resident));
        if !resident {
            proc.running.hang_up();
        }
        let deadline = Instant::now() + self.timeout;
        let mut parser = self.kind.parser();
        // Some(状态, 说完了没有)；None = 进程没说完最后一行就没了。
        let ended = 'turn: loop {
            if cancel.load(Ordering::Relaxed) {
                break Some((Status::Cancelled, false));
            }
            if Instant::now() >= deadline {
                break Some((Status::Timeout, false));
            }
            let line = match proc.running.lines.recv_timeout(WAKE) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break None,
            };
            for event in parser.line(&line) {
                if let Event::End { failed } = event {
                    break 'turn Some((failed.unwrap_or(Status::Finished), true));
                }
                if let Some(status) = on(event) {
                    break 'turn Some((status, false));
                }
            }
        };
        match ended {
            Some((status, said)) => (status, (said && resident).then_some(proc)),
            None => {
                let Proc { running, _files, .. } = proc;
                let tail: Vec<char> = running.stop().trim().chars().rev().take(300).collect();
                (failure(self.kind, None, false, &tail.into_iter().rev().collect::<String>()), None)
            }
        }
    }

    /// 跑一轮。用户那条消息已经写进会话；返回（结束原因，这一轮的改动）：改动交回给会话循环做一次撤销和当场建议。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn turn(&self, chat: &Chat, session: Id, resume: Option<(String, u64)>, since: u64, cancel: &AtomicBool, emit: &mut dyn FnMut(SessionEvent)) -> Result<(Status, Vec<Done>), String> {
        let Some(exe) = self.find() else { return Ok((Status::NoCli(self.kind), Vec::new())) };
        if !self.mcp.is_file() {
            return Ok((Status::Failed(format!("缺少 {}", self.mcp.display())), Vec::new()));
        }
        let last = chat.engine.store().messages(session).map_err(|e| e.to_string())?.pop().ok_or("会话是空的")?;
        let said: Vec<&str> = last.blocks.iter().filter_map(|b| match b {
            Block::Context { text } | Block::Text { text } | Block::Picks { text, .. } => Some(text.as_str()),
            _ => None,
        }).collect();
        // 系统提示整个换成软件内聊天那一份（聊天几条 + 操作指南）：CLI 自带的提示讲的是写代码、读文件，那些工具这里全关了；
        // kb-mcp 带着令牌时不再发指南，所以只有一份。
        let conversation = resume.as_ref().map(|r| r.0.as_str());
        let proc = match self.slot.take(conversation) {
            Some(proc) => proc,
            None => self.launch(chat, &exe, conversation)?,
        };
        let ctx = Ctx { session: Some(session.to_string()), model: Some(self.label().to_string()), deny: chat.deny.clone(), ..Ctx::new(Actor::Ai) };
        let grant = chat.engine.grant(&proc.key, ctx, chat.ai.max_tool_calls, chat.ai.hold.clone());
        // 常驻进程第二轮起不一定再报开场（会话 id），所以先当它还是接着的那个会话。
        let (mut group, mut cli_session, mut model, mut answered) = (Group::default(), proc.conversation.clone(), self.label().to_string(), false);
        let (ended, kept) = self.talk(proc, &said.join("

"), cancel, |event| {
            match event {
                Event::Init { session: id, model: m, connected } => {
                    cli_session = Some(id);
                    if !m.is_empty() {
                        model = m;
                    }
                    if !connected {
                        return Some(Status::Failed("知识库工具没接上".into()));
                    }
                }
                Event::Usage(tokens) => chat.record(session, chat.task(), &model, tokens),
                event => {
                    // 这里不能直接 `?` 出去：已经写进库的改动要照常交回去进撤销历史。
                    if matches!(event, Event::Blocks(_)) && group.complete() && let Err(e) = group.write(chat, session, None) {
                        return Some(Status::Failed(e));
                    }
                    answered |= matches!(event, Event::Blocks(_) | Event::Delta(_));
                    group.take(event, &grant, emit);
                }
            }
            None
        });
        // 这一轮的话说完了（或进程已在 `talk` 里停掉）；再作废凭据：作废时会等正在写的那一下写完，之后这一轮的改动就是定数了。
        // 留着的常驻进程两轮之间没有开着的凭据，它的 kb-mcp 写不进来。
        let (calls, over) = grant.close();
        chat.hold_all(grant.take_held());
        let status = match ended {
            Status::Finished if over => Status::ToolLimit,
            status => status,
        };
        if !group.partial.is_empty() {
            let text = std::mem::take(&mut group.partial);
            group.shown.push(Block::Text { text });
        }
        // 记不记它的会话 id：说上了话、或本来就是续聊（没登录、额度用完时那个会话还在）才记。
        // 认不出的失败不记，下一句从头开一个：续聊本身坏了也能自己好，不用重试。
        if let Some(mut proc) = kept {
            proc.conversation = cli_session.clone();
            self.slot.put(proc);
        }
        let mark = cli_session.filter(|_| !matches!(status, Status::Failed(_)) && (answered || resume.is_some()));
        // 写不进库也不能丢 `calls`：已经写进库的改动要照常交回去进撤销历史，所以这里的错变成状态，不用 `?` 出去。
        let status = match group.write(chat, session, mark.map(|session| Block::CliSession { cli: self.kind.key().into(), session, since })) {
            Ok(()) => status,
            Err(e) => Status::Failed(e),
        };
        Ok((status, calls))
    }
}

#[cfg(test)]
mod tests;
