//! 快照的发布处（plan.md 4.3）：最新快照放在 ArcSwap 里，读的人不等锁；
//! 每次发布后通知订阅者（界面借此知道该重画了）。写入线程是唯一的发布者。

use std::sync::{Arc, Mutex};

use arc_swap::ArcSwap;
use kb_domain::Snapshot;

type Listener = Box<dyn Fn() + Send>;

pub struct Feed {
    snap: ArcSwap<Snapshot>,
    listeners: Mutex<Vec<Listener>>,
}

impl Feed {
    pub fn new(snap: Snapshot) -> Feed {
        Feed { snap: ArcSwap::from_pointee(snap), listeners: Mutex::new(Vec::new()) }
    }

    pub fn load_full(&self) -> Arc<Snapshot> {
        self.snap.load_full()
    }

    /// 以后每次发布都调用 `f`（在写入线程上，所以 `f` 要快：发个事件就返回）。
    pub fn subscribe(&self, f: impl Fn() + Send + 'static) {
        self.listeners.lock().expect("订阅表锁坏了").push(Box::new(f));
    }

    pub(crate) fn publish(&self, snap: Snapshot) {
        self.snap.store(Arc::new(snap));
        self.notify();
    }

    /// 只通知订阅者、不换快照（附件文字变了，快照里的卡没变）。
    pub(crate) fn notify(&self) {
        for f in self.listeners.lock().expect("订阅表锁坏了").iter() {
            f();
        }
    }
}
