//! 手动备份和从备份恢复的后台线程（design/data.md「备份和恢复」）。界面不阻塞：线程做完把一句话（或要打开的文件夹）排回自己的队列，
//! 外壳放进全局状态条（`Reply::Said`）或换到恢复出来的库（`Reply::Restored`）。真正的活在 kb-store `backup`，命令行用同一份。

use std::{path::PathBuf, thread};

use kb_store::backup;

use super::{Reply, Request, Worker};

impl Worker {
    /// 备份到用户选的文件夹，文件名带日期时间。
    pub(super) fn backup(&self, dir: PathBuf) {
        let (store, vault, back) = (self.engine.shared_store(), self.vault.clone(), self.back.clone());
        self.say("正在备份…");
        thread::spawn(move || {
            let r = backup::backup(&*store, &vault, &dir.join(backup::backup_name(crate::brand::NAME)));
            let _ = back.send(Request::Push(Reply::Said(r.map_or_else(|e| e, |_| "已备份".into()))));
        });
    }

    /// 从备份恢复成它旁边的新文件夹，做完请外壳换过去。
    pub(super) fn restore(&self, zip: PathBuf) {
        let back = self.back.clone();
        self.say("正在恢复…");
        thread::spawn(move || {
            let r = backup::restore(&zip, &backup::restore_dir_for(&zip));
            let _ = back.send(Request::Push(match r {
                Ok(dir) => Reply::Restored(dir),
                Err(e) => Reply::Said(e),
            }));
        });
    }

    fn say(&self, text: &str) {
        let _ = self.back.send(Request::Push(Reply::Said(text.into())));
    }
}
