//! 投递口（design/inbox.md 5.1、sync.md 第 3 节）：知识库里的 `inbox/` 加 `[import] drop_dirs`，出现的文件导入成草稿卡后移走
//! （Markdown、文本变成 notes/ 里的卡，图片、PDF 复制进 files/ 后删掉这里的）。一条 notify 监听加一条 kb-import-drop 线程，启动时先扫一遍。
//! kb-store 的监听仍只管 notes/。
//!
//! 每个文件一个 batch，操作 id 由文件名和内容哈希算出：崩溃在"建好卡、还没删"之间，或两台电脑都收到同一个文件，
//! 再交一次时存储认出同一个 id，直接当做过（`Ctx::op`）。

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    thread::{self, JoinHandle},
    time::{Duration, SystemTime},
};

use kb_domain::{fnv64_parts, Snapshot, Status, Store};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::json;

use crate::{
    pipeline::{Pipeline, Shared},
    provenance::{Batch, Provenance},
    tree::{Kind, Tree},
    Settings, Submit,
};

/// 知识库里的投递口。
pub const INBOX_DIR: &str = "inbox";

/// 最后一个动静之后安静这么久才收，修改时间比这近的文件也等下一轮：手机同步、复制常常分几次写完。
const QUIET: Duration = Duration::from_millis(500);

enum Msg {
    Changed,
    Stop,
}

/// 拿着就一直在收；drop 时停监听、等线程收完手上那个文件退出。
pub struct DropBox {
    _watcher: RecommendedWatcher,
    tx: mpsc::Sender<Msg>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for DropBox {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// 开始监听投递口（`inbox/` 没有就建）。`submit` 同 `run`：界面接命令线程。
pub fn watch(store: Arc<dyn Store>, vault: &Path, settings: &Settings, submit: impl Submit + Send + 'static) -> Result<DropBox, String> {
    let inbox = vault.join(INBOX_DIR);
    fs::create_dir_all(&inbox).map_err(|e| format!("建不了 {}：{e}", inbox.display()))?;
    let dirs: Vec<PathBuf> = std::iter::once(inbox).chain(settings.drop_dirs.iter().map(|d| vault.join(d))).collect();
    let (tx, rx) = mpsc::channel();
    let on = tx.clone();
    let mut w = notify::recommended_watcher(move |_: notify::Result<notify::Event>| {
        let _ = on.send(Msg::Changed);
    })
    .map_err(|e| format!("监听不了投递口：{e}"))?;
    for d in &dirs {
        // 列在设置里但不存在的文件夹（同步盘还没挂上）先跳过，下次打开再试。
        if d.is_dir() {
            w.watch(d, RecursiveMode::NonRecursive).map_err(|e| format!("监听不了 {}：{e}", d.display()))?;
        }
    }
    let thread = thread::Builder::new()
        .name("kb-import-drop".into())
        .spawn(move || {
            let mut submit = submit;
            let mut dirty = true;
            loop {
                let msg = if dirty { rx.recv_timeout(QUIET) } else { rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) };
                match msg {
                    Ok(Msg::Changed) => dirty = true,
                    Ok(Msg::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => dirty = sweep(&*store, &dirs, &mut submit),
                }
            }
        })
        .map_err(|e| format!("起不了投递口线程：{e}"))?;
    Ok(DropBox { _watcher: w, tx, thread: Some(thread) })
}

/// 收一遍所有投递口；有文件还太新（可能没写完）就返回 true，过一会儿再来。
/// 一轮扫描共用的：快照和判重索引。收下一个文件写进了库才作废（下一个文件的判重要看得到它）。
type Round = Option<(Arc<Snapshot>, Shared)>;

fn sweep(store: &dyn Store, dirs: &[PathBuf], submit: &mut dyn Submit) -> bool {
    let mut again = false;
    let mut round: Round = None;
    for d in dirs {
        let Ok(items) = fs::read_dir(d) else { continue };
        for item in items.flatten() {
            let path = item.path();
            let name = item.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || !path.is_file() || Kind::of(&name).is_none() {
                continue;
            }
            let fresh = item.metadata().and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() < QUIET);
            if fresh {
                again = true;
                continue;
            }
            if let Err(e) = take(store, &path, &name, submit, &mut round) {
                eprintln!("投递口收不了 {name}：{e}");
            }
        }
    }
    again
}

/// 一个文件：建成草稿卡（同一条管线），写成了再删掉投递口里的那份。读进来的字节算操作 id，也交给管线用，不读第二遍。
fn take(store: &dyn Store, path: &Path, name: &str, submit: &mut dyn Submit, round: &mut Round) -> Result<(), String> {
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let op = format!("drop-{:016x}", fnv64_parts(&[name.as_bytes(), &[0], &data]));
    let (snap, shared) = round.get_or_insert_with(|| {
        let snap = store.snapshot();
        let shared = Shared::new(&snap);
        (snap, shared)
    });
    let from = Provenance::dropped(&Batch::now(), path);
    let mut pipe = Pipeline::new(Tree::read(path)?, from, Status::Draft, snap, shared, store, Some(data))?;
    let units = pipe.units().to_vec();
    let steps: Vec<_> = units.iter().flat_map(|&u| pipe.steps(u)).collect();
    pipe.keep_exports();
    // 认不出、读不了、附件放不进：东西还没进库，投递口里的这一份不能删。
    if !pipe.failures().is_empty() {
        return Err("读不了或放不进 files/".into());
    }
    if units.is_empty() && pipe.unrecognized() {
        return Err("认不出：不是 ChatGPT 或 Claude 的对话导出".into());
    }
    if units.is_empty() {
        return Err("里面没有能导入的内容".into());
    }
    if !steps.is_empty() {
        let done = submit.batch(json!({ "commands": steps }), Some(op));
        *round = None; // 成败都作废：写进去了要看得到新卡，没写成预定的名字和 id 也不能留着
        done?;
    }
    fs::remove_file(path).map_err(|e| e.to_string())
}
