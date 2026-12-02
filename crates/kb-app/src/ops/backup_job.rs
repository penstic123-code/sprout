//! 手动备份和从备份恢复的后台线程（design/data.md「备份和恢复」）。界面不阻塞：线程做完把一句话（或要打开的文件夹）排回自己的队列，
//! 外壳放进全局状态条（`Reply::Said`）或换到恢复出来的库（`Reply::Restored`）。真正的活在 kb-store `backup`，命令行用同一份。

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    thread::{self, JoinHandle},
};

use kb_store::backup;

use super::{Reply, Request, Worker};

/// 还在跑的备份 / 恢复线程。退出和换库重启前要等它们做完（`wait`）：进程一走，线程就停在半路，
/// 备份只剩 `.partial`、恢复只剩 `.partial` 文件夹（都不会被当成成品，但这次白做了）。
static RUNNING: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

/// 备份只许一个在跑：两个同一分钟开始会重名，也没有必要同时打两份包。
static BACKING_UP: AtomicBool = AtomicBool::new(false);

fn track(job: JoinHandle<()>) {
    let mut jobs = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    jobs.retain(|j| !j.is_finished());
    jobs.push(job);
}

/// 等备份 / 恢复线程做完。退出的唯一入口（main.rs 窗口关了之后）调它，换库重启也走同一处。
pub fn wait() {
    let jobs = std::mem::take(&mut *RUNNING.lock().unwrap_or_else(|e| e.into_inner()));
    jobs.into_iter().for_each(|j| _ = j.join());
}

impl Worker {
    /// 备份到用户选的文件夹，文件名带日期时间。
    pub(super) fn backup(&self, dir: PathBuf) {
        if BACKING_UP.swap(true, Ordering::SeqCst) {
            return self.say("正在备份");
        }
        let (store, vault, back) = (self.engine.shared_store(), self.vault.clone(), self.back.clone());
        self.say("正在备份…");
        track(thread::spawn(move || {
            let r = backup::backup(&*store, &vault, &dir.join(backup::backup_name(crate::brand::NAME)));
            BACKING_UP.store(false, Ordering::SeqCst);
            let _ = back.send(Request::Push(Reply::Said(r.map_or_else(|e| e, |_| "已备份".into()))));
        }));
    }

    /// 从备份恢复成它旁边的新文件夹，做完请外壳换过去。
    pub(super) fn restore(&self, zip: PathBuf) {
        let back = self.back.clone();
        self.say("正在恢复…");
        track(thread::spawn(move || {
            let r = backup::restore(&zip, &backup::restore_dir_for(&zip));
            let _ = back.send(Request::Push(match r {
                Ok(dir) => Reply::Restored(dir),
                Err(e) => Reply::Said(e),
            }));
        }));
    }

    fn say(&self, text: &str) {
        let _ = self.back.send(Request::Push(Reply::Said(text.into())));
    }
}
