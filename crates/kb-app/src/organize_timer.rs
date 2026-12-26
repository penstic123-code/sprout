//! 每日整理的定时检查（chat-ai.md「每日整理」）。检查由命令线程（ops.rs）做：按截止时刻每隔 `TICK` 看一眼钟，
//! 不靠"等请求超时"那一支（否则一直有请求时检查一直往后推，整理总在用户停手 30 秒后才开始）。
//! 到点（kb-ai 的 `due`）就起一条整理线程跑 `kb_ai::organize`：模型调用几十秒到几分钟，命令线程照常处理拖动、编辑。
//! 整理线程里的写入和 AI 聊天一轮一样，由 kb-ai 经命令层交给写入线程（kb-app 自己的 `exec` 仍只在命令线程上）；
//! 跑的过程中把进度（做到哪一步、做了哪类事）和结果经 `Request::Push` 推给界面（organize_event.rs），聊天栏状态行的整理钮显示；
//! 跑完把整轮的操作 id 经内部请求（`Request::Organized`）送回命令线程，由它记成一次动作（Ctrl+Z 一下撤掉整轮）。
//! 线程句柄和取消标志归命令线程（这里的 `Timer`）：同时只跑一轮；用户点「停止」只置取消（`cancel`，线程在当前一步停下、照常送回已做的），关窗口置取消并等它（`stop`）。
//! 「现在整理」不用叫醒谁：命令线程每处理完一个请求都会 `check` 一次，`now` 把截止时刻拨到此刻，同一圈里就起了。
//! 设置用命令线程手里那份（settings.rs），设置面板改了时间重读后下一次检查就看到；读不了设置就不整理。

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use chrono::{Datelike, Local, Timelike};
use kb_ai::{providers, ChatBackend, Models, Task};
use kb_command::Engine;

use crate::{
    ops::{Back, Reply, Request},
    organize_event::Event,
    settings::Settings,
};

/// 多久看一次钟。
pub const TICK: Duration = Duration::from_secs(30);

/// 正在跑的那一轮整理。
struct Running {
    handle: JoinHandle<()>,
    cancel: Arc<AtomicBool>,
    /// 起的这一天（自 CE 起的天数）：跑完（成功、失败、用户停止都算）记今天跑过，关窗口打断的不记，下次启动还会补上。
    today: i64,
}

pub struct Timer {
    /// 用户点了「现在整理」：下一次看钟不看时刻，直接起一轮。
    force: bool,
    /// 下一次看钟的时刻。
    next: Instant,
    running: Option<Running>,
}

impl Timer {
    pub fn new() -> Self {
        Self { force: false, next: Instant::now() + TICK, running: None }
    }

    /// 命令线程等请求最多等多久：到下一次看钟为止。
    pub fn wait(&self) -> Duration {
        self.next.saturating_duration_since(Instant::now())
    }

    /// 到了看钟的时刻就看一眼：到点、没有在跑的整理、设置读到了，就起整理线程。
    /// settings 为 None：设置读不了（原因已经给界面），这次不整理。`using`：选的连接此刻能用的那条（`Conns::using`），None = 不整理。
    /// tell：命令线程自己的请求口，整理线程用它推进度和送回整轮的操作 id（失败是空的）。
    pub fn check(&mut self, engine: &Arc<Engine>, vault: &Path, settings: Option<Arc<Settings>>, using: Option<ChatBackend>, tell: Back) {
        let now = Instant::now();
        if now < self.next {
            return;
        }
        self.next = now + TICK;
        let Some(settings) = settings else { return };
        if self.running.is_some() {
            return;
        }
        let force = std::mem::take(&mut self.force);
        let clock = Local::now();
        let today = i64::from(clock.date_naive().num_days_from_ce());
        if !force && !kb_ai::due(&settings.ai.organize, kb_ai::last_run(vault), today, clock.hour() * 60 + clock.minute()) {
            return;
        }
        // 选的连接用不了就不整理，也不记今天跑过：不拿假模型去改真库。「现在整理」那一下会先问连接，没有就当场说（ops/mod.rs），这里只是不起。
        let Some(using) = using else { return };
        let cancel = Arc::new(AtomicBool::new(false));
        let (engine, stop, vault) = (engine.clone(), cancel.clone(), vault.to_path_buf());
        let handle = thread::spawn(move || {
            let push = |e| _ = tell.send(Request::Push(Reply::Organize(e)));
            let report = run(engine, &settings.ai, using, &vault, &stop, &mut |p| push(Event::from(p)));
            let ops = report.as_ref().map(|r| r.ops.clone()).unwrap_or_default();
            push(Event::Done(report.and_then(Event::summary)));
            _ = tell.send(Request::Organized(ops));
        });
        self.running = Some(Running { handle, cancel, today });
    }

    /// 有没有整理在跑（`organize_gate` 公布给聊天 AI 的 organize 命令）。
    pub fn running(&self) -> bool {
        self.running.is_some()
    }

    /// 「现在整理」：立刻看一次钟，并且这一次不管到没到点。正在跑时什么也不记：否则这一下会留着，等这轮跑完又起一轮。
    pub fn now(&mut self) {
        if self.running.is_some() {
            return;
        }
        self.force = true;
        self.next = Instant::now();
    }

    /// 整理线程送回结果之后调：它已经做完，收掉句柄，记今天跑过（失败也记：离线、模型出错不在同一天里每半分钟重试），下次到点可以再起。
    pub fn finished(&mut self, vault: &Path) {
        if let Some(r) = self.running.take() {
            let _ = r.handle.join();
            if let Err(e) = kb_ai::mark_run(vault, r.today) {
                eprintln!("记不下整理日期：{e}");
            }
        }
    }

    /// 用户点了「停止」：让正在跑的整理在当前一步停下；已做的照常由它送回、记成一次动作。
    pub fn cancel(&self) {
        if let Some(r) = &self.running {
            r.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// 关窗口：让正在跑的整理在当前一步停下，并等它（不记今天跑过）。
    pub fn stop(&mut self) {
        self.cancel();
        if let Some(r) = self.running.take() {
            let _ = r.handle.join();
        }
    }
}

/// 整理线程上：造模型、跑一轮；失败打印原因。
fn run(engine: Arc<Engine>, settings: &kb_ai::Settings, using: ChatBackend, vault: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(kb_ai::Progress)) -> Result<kb_ai::OrganizeReport, String> {
    let models = match (using.local(), using.remote()) {
        (Some(kind), _) => Models::Local(kind),
        (None, Some(name)) => {
            let make = |task| providers::make(name, settings, task).map(Arc::from).ok_or_else(|| format!("没有这个模型：{name}"));
            Models::Api { routine: make(Task::Routine)?, hard: make(Task::Hard)? }
        }
        (None, None) => unreachable!("每条连接不是本机 CLI 就是走密钥"),
    };
    kb_ai::organize_with(engine, models, settings, vault, cancel, progress).inspect_err(|e| eprintln!("整理失败：{e}"))
}
