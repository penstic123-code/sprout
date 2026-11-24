//! 对外的存储：一个写入线程 + 一条只读连接 + 快照（plan.md 4.3）。
//! 所有写入排队进同一个线程，所以"核对版本 → 写入"之间不会插进别人的写入。
//! 写入线程空闲时每秒看一眼别的进程有没有写过（`Core::sync`），有就重读并发布，界面跟着更新。

use std::{
    path::Path,
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};

use kb_domain::{Id, Message, OpRecord, Operation, Session, Snapshot, Store, StoreError};
use rusqlite::{Connection, OpenFlags};

use crate::{
    core::{configure, db_path, Core},
    watch,
    feed::Feed,
    err::{fail, Res},
    chat_state, index, op_log,
};

enum Job {
    Op(Operation, mpsc::Sender<Res<u64>>),
    /// notes/ 里有动静（文件监听发来）。
    Scan,
}

/// 最后一个动静之后安静这么久才扫：一次保存常常连着好几个事件。
const QUIET: Duration = Duration::from_millis(200);

pub struct Vault {
    jobs: mpsc::Sender<Job>,
    feed: Arc<Feed>,
    /// 只读连接：WAL 下读不挡写。
    read: Mutex<Connection>,
    _watch: notify::RecommendedWatcher,
}

impl Vault {
    pub fn open(dir: &Path) -> Res<Vault> {
        let mut core = Core::open(dir)?;
        let feed = core.published();
        let read = Connection::open_with_flags(db_path(dir), OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(fail)?;
        configure(&read)?;
        let (jobs, rx) = mpsc::channel::<Job>();
        let on_change = jobs.clone();
        let watcher = watch::start(&dir.join("notes"), move || {
            let _ = on_change.send(Job::Scan);
        })?;
        thread::spawn(move || {
            let mut dirty = false;
            loop {
                match rx.recv_timeout(if dirty { QUIET } else { Duration::from_secs(1) }) {
                    Ok(Job::Op(op, reply)) => {
                        let _ = reply.send(core.apply(&op));
                    }
                    Ok(Job::Scan) => dirty = true,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let done = if dirty { core.scan().map(drop) } else { core.sync() };
                        dirty = false;
                        if let Err(e) = done {
                            eprintln!("读取别处的写入失败：{e}");
                        }
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        Ok(Vault { jobs, feed, read: Mutex::new(read), _watch: watcher })
    }

    /// 快照的发布处：订阅它就能在每次更新后收到通知。
    pub fn feed(&self) -> Arc<Feed> {
        self.feed.clone()
    }

    fn read<T>(&self, f: impl FnOnce(&Connection) -> Res<T>) -> Res<T> {
        f(&*self.read.lock().map_err(fail)?)
    }
}

impl Store for Vault {
    fn snapshot(&self) -> Arc<Snapshot> {
        self.feed.load_full()
    }

    fn apply(&self, op: Operation) -> Res<u64> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::Op(op, tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }

    fn search(&self, query: &str, limit: usize) -> Res<Vec<Id>> {
        self.read(|c| index::search(c, query, limit).map_err(fail))
    }

    fn op(&self, id: &str) -> Res<Option<OpRecord>> {
        self.read(|c| op_log::get(c, id))
    }

    fn ops_after(&self, rev: u64) -> Res<Vec<OpRecord>> {
        self.read(|c| op_log::after(c, rev))
    }

    fn sessions(&self) -> Res<Vec<Session>> {
        self.read(chat_state::sessions)
    }

    fn messages(&self, session: Id) -> Res<Vec<Message>> {
        self.read(|c| chat_state::messages(c, session))
    }
}
