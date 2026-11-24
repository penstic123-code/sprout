//! 热重载的"看文件"：后台线程定时比较修改时间，变了就回调（plan.md 5.5）。
//! 用轮询而不是系统通知：编辑器保存时常是"写临时文件再改名"，轮询对这些写法都一样可靠；
//! 间隔远小于"一秒内生效"的要求，开销可以忽略。

use std::{path::PathBuf, thread, time::{Duration, SystemTime}};

const INTERVAL: Duration = Duration::from_millis(200);

pub fn watch(files: Vec<PathBuf>, on_change: impl Fn() + Send + 'static) {
    let stamp = move || -> Vec<Option<SystemTime>> {
        files.iter().map(|f| f.metadata().and_then(|m| m.modified()).ok()).collect()
    };
    thread::spawn(move || {
        let mut last = stamp();
        loop {
            thread::sleep(INTERVAL);
            let now = stamp();
            if now != last {
                last = now;
                on_change();
            }
        }
    });
}
