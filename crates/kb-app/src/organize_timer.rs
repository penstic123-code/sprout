//! 每日整理的定时检查（chat-ai.md「每日整理」）。检查由命令线程（ops.rs）做：按截止时刻每隔 `TICK` 看一眼钟，
//! 不靠"等请求超时"那一支（否则一直有请求时检查一直往后推，整理总在用户停手 30 秒后才开始）。
//! 到点（kb-ai 的 `due`）就起一条整理线程跑 `kb_ai::organize`：模型调用几十秒到几分钟，命令线程照常处理拖动、编辑。
//! 整理线程里的写入和 AI 聊天一轮一样，由 kb-ai 经命令层交给写入线程（kb-app 自己的 `exec` 仍只在命令线程上）；
//! 跑完把整轮的操作 id 经内部请求（`Request::Organized`）送回命令线程，由它记成一次动作（Ctrl+Z 一下撤掉整轮）。
//! 线程句柄和取消标志归命令线程（这里的 `Timer`）：同时只跑一轮，关窗口时置取消、等它在当前一步停下。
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
use kb_ai::{secret, ChatBackend, Conns, Logins, Models, Task};
use kb_command::Engine;

use crate::{ai::make_provider, settings::Settings};

/// 多久看一次钟。
pub const TICK: Duration = Duration::from_secs(30);

/// 正在跑的那一轮整理。
struct Running {
    handle: JoinHandle<()>,
    cancel: Arc<AtomicBool>,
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
    /// settings 为 None：设置读不了（原因已经给界面），这次不整理。done 在整理线程上调，带整轮的操作 id（失败是空的）。
    pub fn check(&mut self, engine: &Arc<Engine>, vault: &Path, settings: Option<Arc<Settings>>, logins: Logins, done: impl FnOnce(Vec<String>) + Send + 'static) {
        let now = Instant::now();
        if now < self.next {
            return;
        }
        self.next = now + TICK;
        let force = std::mem::take(&mut self.force);
        let Some(settings) = settings else { return };
        if self.running.is_some() {
            return;
        }
        let clock = Local::now();
        let today = i64::from(clock.date_naive().num_days_from_ce());
        if !force && !kb_ai::due(&settings.ai.organize, kb_ai::last_run(vault), today, clock.hour() * 60 + clock.minute()) {
            return;
        }
        // 一条能用的连接都没有就不整理，也不记今天跑过：不拿假模型去改真库。「现在整理」那一下会先问 `backend`，没有就在状态条说（ops/mod.rs），这里只是不起。
        let Some(using) = backend(&settings.ai, logins).using() else { return };
        let cancel = Arc::new(AtomicBool::new(false));
        let (engine, stop, vault) = (engine.clone(), cancel.clone(), vault.to_path_buf());
        let handle = thread::spawn(move || {
            let ops = run(engine, &settings.ai, using, &vault, &stop);
            // 跑完（成功或失败）才记今天跑过：失败（离线、模型出错）不在同一天里每半分钟重试；
            // 被关窗口打断或进程崩了不记，下次启动还会补上。
            if !stop.load(Ordering::Relaxed) {
                if let Err(e) = kb_ai::mark_run(&vault, today) {
                    eprintln!("记不下整理日期：{e}");
                }
            }
            done(ops.unwrap_or_default())
        });
        self.running = Some(Running { handle, cancel });
    }

    /// 「现在整理」：立刻看一次钟，并且这一次不管到没到点。
    pub fn now(&mut self) {
        self.force = true;
        self.next = Instant::now();
    }

    /// 整理线程送回结果之后调：它已经做完，收掉句柄，下次到点可以再起。
    pub fn finished(&mut self) {
        if let Some(r) = self.running.take() {
            let _ = r.handle.join();
        }
    }

    /// 关窗口：让正在跑的整理在当前一步停下，并等它。
    pub fn stop(&mut self) {
        if let Some(r) = &self.running {
            r.cancel.store(true, Ordering::Relaxed);
        }
        self.finished();
    }
}

/// 整理按哪条连接走：和聊天同一个选择、同一个退路（kb_ai::Conns）；`using()` 是 None 就是一条都用不了。
pub fn backend(settings: &kb_ai::Settings, logins: Logins) -> Conns {
    Conns::now(settings, secret::get().ok().flatten().is_some(), logins)
}

/// 整理线程上：造模型、跑一轮，返回整轮的操作 id；失败打印原因返回 None。
fn run(engine: Arc<Engine>, settings: &kb_ai::Settings, using: ChatBackend, vault: &Path, cancel: &AtomicBool) -> Option<Vec<String>> {
    let make = |task| make_provider(settings, true, task).map(|(p, _)| p).inspect_err(|e| eprintln!("整理造不出模型：{e}")).ok();
    let models = match using.local() {
        Some(kind) => Models::Local(kind),
        None => Models::Api { routine: make(Task::Routine)?, hard: make(Task::Hard)? },
    };
    kb_ai::organize_with(engine, models, settings, vault, cancel).inspect_err(|e| eprintln!("整理失败：{e}")).ok().map(|r| r.ops)
}
