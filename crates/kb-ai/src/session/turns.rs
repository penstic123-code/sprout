//! 在跑的聊天轮：后台线程、取消标记、退出时的收尾（`Chat::start` 起线程后交给这里登记）。

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
        Arc,
    },
    thread,
};

use crate::event::SessionEvent;

/// 还在跑的轮（取消标记 + 线程）：程序退出时 `stop_turns` 靠它停并等，不让本机 CLI 和它的 kb-mcp 变孤儿。
static LIVE: std::sync::Mutex<Vec<(Arc<AtomicBool>, thread::JoinHandle<()>)>> = std::sync::Mutex::new(Vec::new());

/// 退出时的唯一收尾：立起所有在跑的轮的取消标记，最多等 `wait`，让各线程自己走完 `Running::drop`（杀掉 CLI 进程树，各平台一致）。
/// 超时没停下的不再等（进程马上退出）。
pub fn stop_turns(wait: std::time::Duration) {
    let turns = std::mem::take(&mut *LIVE.lock().unwrap_or_else(|e| e.into_inner()));
    for (cancel, _) in &turns {
        cancel.store(true, Ordering::Relaxed);
    }
    let end = std::time::Instant::now() + wait;
    for (_, h) in turns {
        while !h.is_finished() && std::time::Instant::now() < end {
            thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}

/// 一轮对话在后台线程里跑；界面读 `events`，要停就调 `cancel`。
pub struct TurnHandle {
    pub events: Receiver<SessionEvent>,
    cancel: Arc<AtomicBool>,
}

impl TurnHandle {
    /// 登记刚起的线程（退出时 `stop_turns` 靠它停并等），并造出交给界面的句柄。
    pub(super) fn register(events: Receiver<SessionEvent>, cancel: Arc<AtomicBool>, worker: thread::JoinHandle<()>) -> TurnHandle {
        let mut live = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        live.retain(|(_, h)| !h.is_finished());
        live.push((cancel.clone(), worker));
        TurnHandle { events, cancel }
    }
}

impl TurnHandle {
    /// 只立起取消标记：后台线程在下一次醒来（cancel_poll_secs）就断开连接，照常按 `Action` → `Done(Cancelled)` 的顺序收尾。
    /// 不在这里抢发 Done：已经写进库的改动要靠随后的 `Action` 进撤销历史，所以想要它的调用方得把 `events` 读到 Done 为止。
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    #[doc(hidden)]
    pub fn for_test(events: Receiver<SessionEvent>) -> TurnHandle {
        TurnHandle { events, cancel: Arc::new(AtomicBool::new(false)) }
    }
}

impl Drop for TurnHandle {
    /// 没人再听这一轮了（关窗口）就停掉它：后台线程不再白白等网络、调工具。已经说完的一轮再"停"一次什么也不做。
    fn drop(&mut self) {
        self.cancel();
    }
}

