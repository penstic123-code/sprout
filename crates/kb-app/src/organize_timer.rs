//! 每日整理的定时器（chat-ai.md「每日整理」）：一个后台线程，每隔一会儿看一眼 settings 的 `[organize] time`，
//! 到点（kb-ai 的 `due`）就在这个线程上跑 `kb_ai::organize`——阻塞的只是这个线程，界面和命令线程照常。
//! 跑完把整轮改动的操作 id 交给命令线程记成一次动作（Ctrl+Z 一下撤掉整轮），同时让聊天栏刷新会话列表。
//! 每次检查都重读设置，设置面板改了时间不用通知这里。
//! 只拿命令层的弱引用：关窗口时它不拖住知识库（存储的 drop 要停监听、等写入线程），每次到点才临时升级。

use std::{
    path::PathBuf,
    sync::{Arc, Weak, atomic::{AtomicBool, Ordering}, mpsc::Sender},
    thread::{self, JoinHandle},
    time::Duration,
};

use chrono::{Datelike, Local, Timelike};
use kb_ai::{Settings, secret};
use kb_command::Engine;

use crate::{ai::make_provider, ops::Request};

/// 多久看一次钟。
const TICK: Duration = Duration::from_secs(30);

/// `cancel`：关窗口时置位，正在跑的整理在当前一步停下；调用方再 `unpark` 返回的线程，等待中的它马上醒来退出。
pub fn spawn(engine: Weak<Engine>, vault: PathBuf, tx: Sender<Request>, cancel: Arc<AtomicBool>) -> JoinHandle<()> {
    thread::spawn(move || loop {
        let Some(engine) = engine.upgrade() else { return }; // 知识库已经关了
        let done = tick(&engine, &vault, &cancel);
        drop(engine);
        if let Some(ops) = done {
            if tx.send(Request::Organized(ops)).is_err() {
                return; // 界面已经关了
            }
        }
        thread::park_timeout(TICK);
        if cancel.load(Ordering::Relaxed) {
            return;
        }
    })
}

/// 到点就整理一次，返回整轮改动的操作 id；没到点或失败返回 None。
fn tick(engine: &Arc<Engine>, vault: &std::path::Path, cancel: &AtomicBool) -> Option<Vec<String>> {
    let settings = Settings::load(Some(vault)).inspect_err(|e| eprintln!("整理读不了设置：{e}")).ok()?;
    let now = Local::now();
    let today = i64::from(now.date_naive().num_days_from_ce());
    if !kb_ai::due(&settings.organize, kb_ai::last_run(vault), today, now.hour() * 60 + now.minute()) {
        return None;
    }
    // 先记下今天跑过：失败（离线、模型出错）也不在同一天里每半分钟重试。
    kb_ai::mark_run(vault, today).inspect_err(|e| eprintln!("记不下整理日期：{e}")).ok()?;
    let has_key = secret::get().ok().flatten().is_some();
    let (provider, _) = make_provider(&settings, has_key, true).inspect_err(|e| eprintln!("整理造不出模型：{e}")).ok()?;
    kb_ai::organize(engine.clone(), provider, &settings, cancel).inspect_err(|e| eprintln!("整理失败：{e}")).ok().map(|r| r.ops)
}
