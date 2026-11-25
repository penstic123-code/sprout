//! 每日整理的定时检查（chat-ai.md「每日整理」）：不是独立线程，由命令线程（ops.rs）的 `recv_timeout` 每隔 `TICK` 调一次 `tick`。
//! 到点（kb-ai 的 `due`）就在命令线程上跑 `kb_ai::organize`：整理期间别的请求排队，跑完再处理（谁发起写入只有命令线程一处）。
//! 设置用命令线程手里那份（settings.rs），设置面板改了时间重读后下一次检查就看到。
//! 跑完把整轮改动的操作 id 还给调用方，由它记成一次动作（Ctrl+Z 一下撤掉整轮）并让聊天栏刷新会话列表。

use std::{
    path::Path,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use chrono::{Datelike, Local, Timelike};
use kb_ai::{Settings, secret};
use kb_command::Engine;

use crate::ai::make_provider;

/// 多久看一次钟。
pub const TICK: Duration = Duration::from_secs(30);

/// 到点就整理一次，返回整轮改动的操作 id；没到点或失败返回 None。`cancel`：关窗口时置位，正在跑的整理在当前一步停下。
pub fn tick(engine: &Arc<Engine>, vault: &Path, settings: &Settings, cancel: &AtomicBool) -> Option<Vec<String>> {
    let now = Local::now();
    let today = i64::from(now.date_naive().num_days_from_ce());
    if !kb_ai::due(&settings.organize, kb_ai::last_run(vault), today, now.hour() * 60 + now.minute()) {
        return None;
    }
    // 先记下今天跑过：失败（离线、模型出错）也不在同一天里每半分钟重试。
    kb_ai::mark_run(vault, today).inspect_err(|e| eprintln!("记不下整理日期：{e}")).ok()?;
    let has_key = secret::get().ok().flatten().is_some();
    let (provider, _) = make_provider(settings, has_key, true).inspect_err(|e| eprintln!("整理造不出模型：{e}")).ok()?;
    kb_ai::organize(engine.clone(), provider, settings, cancel).inspect_err(|e| eprintln!("整理失败：{e}")).ok().map(|r| r.ops)
}
