//! 本机 CLI（Claude Code / Codex）当"不带工具的一次问答"用（整理里写概念、判断隐藏联系，organize_ask.rs）：和聊天走同一个找 CLI、
//! 起进程、读流的代码，只是不连 kb-mcp、不给任何工具，所以它能是一个普通的 `ModelProvider`。带工具的整理步骤走 `Chat::local_with`。

use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::RecvTimeoutError,
    },
    time::Instant,
};

use kb_domain::{Block, Tokens};

use super::{process, Event, Files, Launch, LocalCli, WAKE};
use crate::{
    event::Status,
    provider::{ModelError, ModelEvent, ModelProvider, Stop, TurnRequest},
};

pub(crate) struct Text {
    cli: LocalCli,
}

impl Text {
    pub(crate) fn new(cli: LocalCli) -> Self {
        Self { cli }
    }
}

/// 失败原因变成会话循环认得的模型错误。
fn refused(status: Status) -> ModelError {
    match status {
        Status::CliLogin(_) => ModelError::Auth,
        Status::Timeout => ModelError::Timeout,
        Status::Cancelled => ModelError::Cancelled,
        other => ModelError::Api(other.to_string()),
    }
}

impl ModelProvider for Text {
    fn name(&self) -> &str {
        self.cli.kind.key()
    }

    fn model(&self) -> &str {
        self.cli.label()
    }

    fn stream(&self, req: &TurnRequest, cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        static N: AtomicU64 = AtomicU64::new(0);
        let cli = &self.cli;
        let exe = cli.find().ok_or_else(|| ModelError::Api(Status::NoCli(cli.kind).to_string()))?;
        // 只发最后一条用户消息里的文字：整理的问答本来就是一条材料进、一段回复出。
        let material: String = req.history.iter().rev().find_map(|(_, blocks)| {
            let t: Vec<&str> = blocks.iter().filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None }).collect();
            (!t.is_empty()).then(|| t.join("\n\n"))
        }).unwrap_or_default();
        let mut files = Files::default();
        let api = ModelError::Api;
        let cwd = cli.cwd().map_err(api)?;
        let system = files.write(cli.home().join(format!("{}-{}.text.md", std::process::id(), N.fetch_add(1, Ordering::Relaxed))), &req.system).map_err(api)?;
        let launch = Launch { cwd: &cwd, system: &system, tools: None, resume: None };
        let command = cli.kind.command(cli, &exe, &launch, &cli.home(), &mut files).map_err(api)?;
        // 临时文件（`files`）在这一段结束、进程停下之后才删。
        {
            let running = process::spawn(command, material).map_err(|e| ModelError::Api(format!("起不了 {}：{e}", cli.kind.name())))?;
            let (mut parser, mut reply, mut used) = (cli.kind.parser(), String::new(), Tokens::default());
            let deadline = Instant::now() + cli.timeout;
            let ended = 'wait: loop {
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
                        Event::Blocks(blocks) => reply.extend(blocks.iter().filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None })),
                        Event::Usage(t) => used = t,
                        Event::End { failed } => break 'wait Some(failed.unwrap_or(Status::Finished)),
                        _ => {}
                    }
                }
            };
            let stderr = running.stop();
            match ended {
                Some(Status::Finished) => {
                    emit(ModelEvent::Text(reply));
                    emit(ModelEvent::Usage(used));
                    Ok(Stop::EndTurn)
                }
                Some(status) => Err(refused(status)),
                None => Err(ModelError::Api(stderr.trim().chars().take(300).collect())),
            }
        }
    }
}
