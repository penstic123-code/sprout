//! 对外的存储：一个写入线程 + 一条只读连接 + 快照（architecture.md 第 3 节）。
//! 所有写入排队进同一个线程，所以"核对版本 → 写入"之间不会插进别人的写入。
//! 打开时先拿库的主人锁（owner.rs）：别的进程开着就回 `StoreError::Busy`，调用方经 kb-bridge 转发给那个进程。
//! 写入线程空闲时每秒看一眼库有没有被别处写过（`Core::sync`，现在只剩直接开 `Core` 的工具会这样写），有就重读并发布。
//! 关掉（drop）时先停监听、再等写入线程退出、最后放开主人锁：放开时这个库的文件没人再拿着、也没人再写。

use std::{
    path::{Path, PathBuf},
    collections::{HashMap, HashSet},
    sync::{mpsc, Arc, Mutex, OnceLock},
    thread::{self, JoinHandle},
    time::Duration,
};

use notify::Watcher;

use kb_domain::{recall::Review, BlockVec, Excerpt, Hit, Id, Import, Key, MapView, Message, OpRecord, Operation, Retriever, SearchMode, Session, Snapshot, Store, StoreError, Tokens, Usage, UsageDay, VectorStore};
use rusqlite::{Connection, OpenFlags};

use crate::{
    core::{configure, db_path, Core},
    watch,
    feed::Feed,
    err::{fail, Res},
    attach_index, chat_state, concept, embedding, excerpt_index, extract, files, gist, index, map_state, op_log, reading, recall_state, short_id, usage,
};

enum Job {
    Op(Operation, mpsc::Sender<Res<u64>>),
    Vectors(String, Vec<BlockVec>, Vec<(Id, u32)>, mpsc::Sender<Res<()>>),
    Usage(Usage, mpsc::Sender<Res<()>>),
    Backup(PathBuf, Box<dyn FnOnce() -> Result<(), String> + Send>, mpsc::Sender<Res<()>>),
    Concepts(Vec<(Id, u64, String, Vec<String>)>, Vec<Id>, mpsc::Sender<Res<()>>),
    Gists(Vec<(Id, u64, String, String)>, Vec<Id>, mpsc::Sender<Res<()>>),
    ConceptVecs(String, Vec<(Id, u8, Vec<f32>)>, mpsc::Sender<Res<()>>),
    ShortIds(Vec<Id>, mpsc::Sender<Res<Vec<u32>>>),
    /// 名字簿里每篇笔记的文件名：只有写入线程拿得到。
    FileStems(mpsc::Sender<HashMap<Id, String>>),
    /// 导入给一张新卡预定文件名（Store::claim_stem）。
    ClaimStem(Id, String, mpsc::Sender<String>),
    Reading(Id, String, mpsc::Sender<Res<()>>),
    MapView(MapView, mpsc::Sender<Res<()>>),
    /// 取出的文字：不回信（Store::put_extract 不等落盘），出错只记一句，下次打开时补取。
    Extract(String, kb_domain::extract::FileStamp, u64, Option<Vec<kb_domain::extract::Page>>),
    /// notes/ 里有动静（文件监听发来）：这些路径变了；None = 事件丢了，全扫。
    Scan(Option<Vec<PathBuf>>),
    /// 库关掉了：不再扫，写入线程退出（还没扫的动静留给下次打开时的启动扫描）。
    Stop,
}

/// 最后一个动静之后安静这么久才扫：一次保存常常连着好几个事件。
const QUIET: Duration = Duration::from_millis(200);

pub struct Vault {
    jobs: mpsc::Sender<Job>,
    feed: Arc<Feed>,
    /// 只读连接：WAL 下读不挡写。
    read: Mutex<Connection>,
    /// 装上向量检索之后，`retrieve` 走它；没装就只用全文。
    retriever: OnceLock<Arc<dyn Retriever>>,
    /// 往 files/ 放进一个文件之后调它（文件的完整路径）：kb-app 接上取文字的排队（kb_reader::Extractor::add）。
    imported: OnceLock<Box<dyn Fn(&Path) + Send + Sync>>,
    /// 写入线程记下的"附件文字有变的卡"（Core::attach_dirty）。
    attach_dirty: Arc<Mutex<HashSet<Id>>>,
    watch: notify::RecommendedWatcher,
    notes: PathBuf,
    /// 附件文件夹 files/（import_file 往这里放）。
    files: PathBuf,
    recovery: Option<crate::Recovery>,
    /// 读不了的笔记、被搁置的写入（problems.rs）。
    problems: crate::Problems,
    /// drop 时等它退出：它拿着写连接和 Core，不等的话库关了它还可能在扫、在写。
    writer: Option<JoinHandle<()>>,
    /// 主人锁：字段在 drop 函数体（等写入线程）之后才释放，所以别的进程拿到锁时这里已经不写了。
    _owner: std::fs::File,
}

impl Vault {
    pub fn open(dir: &Path) -> Res<Vault> {
        let owner = crate::owner::take(dir)?;
        let mut core = Core::open(dir)?;
        let feed = core.published();
        let attach_dirty = core.attach_dirty();
        let recovery = core.recovery().cloned();
        let problems = core.problems();
        let read = Connection::open_with_flags(db_path(dir), OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(fail)?;
        configure(&read)?;
        let (jobs, rx) = mpsc::channel::<Job>();
        let on_change = jobs.clone();
        let notes = dir.join(kb_domain::note::NOTES_DIR);
        let watcher = watch::start(&notes, move |paths| {
            let _ = on_change.send(Job::Scan(paths));
        })?;
        let writer = thread::spawn(move || {
            // 等安静期结束再扫：full = 要全扫，否则只扫 dirty 里的路径；两者都空就是没动静。
            let mut dirty: HashSet<PathBuf> = HashSet::new();
            let mut full = false;
            let mut more = false;
            loop {
                match rx.recv_timeout(if more { Duration::ZERO } else if full || !dirty.is_empty() { QUIET } else { Duration::from_secs(1) }) {
                    Ok(Job::Op(op, reply)) => {
                        let _ = reply.send(core.apply(&op));
                    }
                    Ok(Job::Vectors(model, put, remove, reply)) => {
                        let _ = reply.send(core.put_vectors(&model, &put, &remove));
                    }
                    Ok(Job::Concepts(put, remove, reply)) => {
                        let _ = reply.send(core.put_concepts(&put, &remove));
                    }
                    Ok(Job::Gists(put, remove, reply)) => {
                        let _ = reply.send(core.put_gists(&put, &remove));
                    }
                    Ok(Job::ConceptVecs(model, put, reply)) => {
                        let _ = reply.send(core.put_concept_vecs(&model, &put));
                    }
                    Ok(Job::Usage(u, reply)) => {
                        let _ = reply.send(core.add_usage(&u));
                    }
                    Ok(Job::Backup(dest, then, reply)) => {
                        // 副本和 then（打包文件）连着做，其间写入线程不收别的活：数据库和文件同一个时间点。
                        let _ = reply.send(core.backup_db(&dest).and_then(|()| then().map_err(StoreError::Failed)));
                    }
                    Ok(Job::ShortIds(ids, reply)) => {
                        let _ = reply.send(core.short_ids(&ids));
                    }
                    Ok(Job::FileStems(reply)) => {
                        let _ = reply.send(core.file_stems());
                    }
                    Ok(Job::ClaimStem(id, title, reply)) => {
                        let _ = reply.send(core.claim_stem(id, &title));
                    }
                    Ok(Job::Reading(book, position, reply)) => {
                        let _ = reply.send(core.set_reading(book, &position));
                    }
                    Ok(Job::MapView(view, reply)) => {
                        let _ = reply.send(core.set_map_view(&view));
                    }
                    Ok(Job::Extract(name, stamp, hash, pages)) => {
                        if let Err(e) = core.put_extract(&name, stamp, hash, pages.as_deref()) {
                            eprintln!("存取出的文字失败：{e}");
                        }
                    }
                    Ok(Job::Scan(Some(paths))) => dirty.extend(paths),
                    Ok(Job::Scan(None)) => full = true,
                    Ok(Job::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        if let Err(e) = core.before_close() {
                            eprintln!("关库前整理失败：{e}");
                        }
                        break;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let done = if full {
                            core.scan().map(drop)
                        } else if !dirty.is_empty() {
                            core.scan_paths(&dirty).map(drop)
                        } else {
                            core.sync()
                        };
                        full = false;
                        dirty.clear();
                        if let Err(e) = done {
                            eprintln!("读取别处的写入失败：{e}");
                        }
                        // 一次一小批；还有活就把超时缩到 0 立刻再来，队列里有写入时 recv 会先取到写入。
                        more = core.maintain().unwrap_or_else(|e| {
                            eprintln!("维护失败：{e}");
                            false
                        });
                    }
                }
            }
        });
        Ok(Vault { jobs, feed, read: Mutex::new(read), retriever: OnceLock::new(), imported: OnceLock::new(), attach_dirty, problems, watch: watcher, notes, files: dir.join(kb_domain::media::FILES_DIR), recovery, writer: Some(writer), _owner: owner })
    }

    /// 每往 files/ 放进一个文件就调一次 `f`（`import_file` 是放文件的唯一入口，attach、粘贴、导入、摘录截图都经它）。只能装一次。
    pub fn on_import(&self, f: impl Fn(&Path) + Send + Sync + 'static) {
        assert!(self.imported.set(Box::new(f)).is_ok(), "on_import 已经装过了");
    }

    /// 打开时数据库坏了或丢了：Some = 白板位置、笔迹、会话和操作日志没了（笔记和关系已从 Markdown 重建）。
    /// 到目前为止记下的问题（读不了的笔记文件、被搁置的写入），界面安静地提示一句。
    pub fn problems(&self) -> Vec<String> {
        self.problems.all()
    }

    pub fn recovery(&self) -> Option<&crate::Recovery> {
        self.recovery.as_ref()
    }

    /// 快照的发布处：订阅它就能在每次更新后收到通知。
    pub fn feed(&self) -> Arc<Feed> {
        self.feed.clone()
    }

    /// 最近 `days` 天的模型用量，按任务、模型汇总（`kb <库> usage`）。
    pub fn usage(&self, days: u32) -> Res<Vec<crate::UsageSum>> {
        self.read(|c| usage::sums(c, days).map_err(fail))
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

    fn retrieve(&self, query: &str, limit: usize, mode: SearchMode) -> Res<Vec<Hit>> {
        match self.retriever.get() {
            Some(r) => r.retrieve(query, limit, mode),
            None => kb_domain::text_hits(self, query, limit),
        }
    }

    fn similar(&self, id: Id, k: usize) -> Res<Vec<(Id, f32)>> {
        self.retriever.get().map_or(Ok(Vec::new()), |r| r.similar(id, k))
    }

    fn embed_concepts(&self) -> Res<()> {
        self.retriever.get().map_or(Ok(()), |r| r.embed_concepts())
    }

    fn hidden_pairs(&self, sources: &[Id], q: &kb_domain::HiddenQuery) -> Res<Vec<kb_domain::HiddenPair>> {
        self.retriever.get().map_or(Ok(Vec::new()), |r| r.hidden_pairs(sources, q))
    }

    fn concept_hashes(&self) -> Res<HashMap<Id, u64>> {
        self.read(|c| concept::hashes(c).map_err(fail))
    }

    fn put_concepts(&self, put: Vec<(Id, u64, String, Vec<String>)>, remove: Vec<Id>) -> Res<()> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::Concepts(put, remove, tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }

    fn gist(&self, id: Id, hash: u64) -> Res<Option<String>> {
        self.read(|c| gist::get(c, id, hash).map_err(fail))
    }

    fn put_gists(&self, put: Vec<(Id, u64, String, String)>, remove: Vec<Id>) -> Res<()> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::Gists(put, remove, tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }

    fn op(&self, id: &str) -> Res<Option<OpRecord>> {
        self.read(|c| op_log::get(c, id))
    }

    fn ops_after(&self, rev: u64) -> Res<Vec<OpRecord>> {
        self.read(|c| op_log::after(c, rev))
    }

    fn readable_ops_after(&self, rev: u64) -> Res<Vec<OpRecord>> {
        self.read(|c| op_log::readable_after(c, rev))
    }

    fn conflicts_after(&self, rev: u64, keys: &[Key]) -> Res<Vec<String>> {
        self.read(|c| op_log::conflicts_after(c, rev, keys))
    }

    fn sessions(&self) -> Res<Vec<Session>> {
        self.read(chat_state::sessions)
    }

    fn messages(&self, session: Id) -> Res<Vec<Message>> {
        self.read(|c| chat_state::messages(c, session))
    }

    fn last_reviews(&self) -> Res<Vec<Review>> {
        self.read(recall_state::latest)
    }

    fn add_usage(&self, u: Usage) -> Res<()> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::Usage(u, tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }

    fn backup_db(&self, dest: &Path, then: Box<dyn FnOnce() -> Result<(), String> + Send>) -> Res<()> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::Backup(dest.to_path_buf(), then, tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }

    fn last_usage(&self, session: Id, task: &str) -> Res<Option<Tokens>> {
        self.read(|c| usage::last(c, session, task).map_err(fail))
    }

    fn usage_days(&self, days: u32) -> Res<Vec<UsageDay>> {
        self.read(|c| usage::days(c, days).map_err(fail))
    }

    fn import_file(&self, file: Import) -> Res<String> {
        let name = files::import(&self.files, file).map_err(|e| StoreError::Failed(format!("放不进 files/：{e}")))?;
        if let Some(f) = self.imported.get() {
            f(&self.files.join(&name));
        }
        Ok(name)
    }

    fn claim_stem(&self, id: Id, title: &str) -> Res<String> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::ClaimStem(id, title.to_string(), tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())
    }

    fn file_stems(&self) -> Res<HashMap<Id, String>> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::FileStems(tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())
    }

    /// 先读：多数调用里的 id 早有号了，不用排进写入线程。
    fn short_ids(&self, ids: &[Id]) -> Res<Vec<u32>> {
        let have = self.read(|c| short_id::find(c, ids).map_err(fail))?;
        if let Some(done) = have.iter().copied().collect::<Option<Vec<u32>>>() {
            return Ok(done);
        }
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::ShortIds(ids.to_vec(), tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }

    fn long_id(&self, n: u32) -> Res<Option<Id>> {
        self.read(|c| short_id::long(c, n).map_err(fail))
    }

    fn excerpts(&self, book: Id) -> Res<Vec<(Id, Excerpt)>> {
        self.read(|c| excerpt_index::of_book(c, book).map_err(fail))
    }

    fn readings(&self) -> Res<Vec<(Id, String)>> {
        self.read(|c| reading::all(c).map_err(fail))
    }

    fn set_reading(&self, book: Id, position: &str) -> Res<()> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::Reading(book, position.into(), tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }

    fn map_views(&self) -> Res<Vec<MapView>> {
        self.read(|c| map_state::all(c).map_err(fail))
    }

    fn map_view(&self, map: &str) -> Res<Option<MapView>> {
        self.read(|c| map_state::get(c, map).map_err(fail))
    }

    fn set_map_view(&self, view: &MapView) -> Res<()> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::MapView(view.clone(), tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }

    fn attachments(&self, node: Option<Id>) -> Res<Vec<kb_domain::extract::Attachment>> {
        self.read(|c| attach_index::attachments(c, node).map_err(fail))
    }

    fn take_attachment_dirty(&self) -> Vec<Id> {
        std::mem::take(&mut *self.attach_dirty.lock().expect("附件脏表锁坏了")).into_iter().collect()
    }

    fn attachment_hit(&self, node: Id, query: &str) -> Res<Option<(kb_domain::extract::FilePage, String)>> {
        self.read(|c| attach_index::hit(c, node, query).map_err(fail))
    }

    fn has_extract(&self, hash: u64) -> Res<bool> {
        self.read(|c| extract::has(c, hash).map_err(fail))
    }

    fn extract(&self, hash: u64) -> Res<Vec<kb_domain::extract::Page>> {
        self.read(|c| extract::get(c, hash).map_err(fail))
    }

    fn extract_stamps(&self) -> Res<HashMap<String, kb_domain::extract::FileStamp>> {
        self.read(|c| extract::stamps(c).map_err(fail))
    }

    fn put_extract(&self, name: &str, stamp: kb_domain::extract::FileStamp, hash: u64, pages: Option<Vec<kb_domain::extract::Page>>) -> Res<()> {
        self.jobs.send(Job::Extract(name.into(), stamp, hash, pages)).map_err(|_| StoreError::Failed("写入线程已退出".into()))
    }
}

impl VectorStore for Vault {
    fn embedded(&self, model: &str) -> Res<HashMap<(Id, u32), String>> {
        self.read(|c| embedding::hashes(c, model).map_err(fail))
    }

    fn all_vectors(&self, model: &str) -> Res<Vec<BlockVec>> {
        self.read(|c| embedding::all(c, model).map_err(fail))
    }

    fn put_vectors(&self, model: &str, put: Vec<BlockVec>, remove: Vec<(Id, u32)>) -> Res<()> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::Vectors(model.into(), put, remove, tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }

    fn concepts(&self, model: &str) -> Res<Vec<kb_domain::Concept>> {
        self.read(|c| concept::all(c, model).map_err(fail))
    }

    fn concepts_unembedded(&self, model: &str) -> Res<Vec<kb_domain::Concept>> {
        self.read(|c| concept::unembedded(c, model).map_err(fail))
    }

    fn put_concept_vecs(&self, model: &str, put: Vec<(Id, u8, Vec<f32>)>) -> Res<()> {
        let (tx, rx) = mpsc::channel();
        let gone = || StoreError::Failed("写入线程已退出".into());
        self.jobs.send(Job::ConceptVecs(model.into(), put, tx)).map_err(|_| gone())?;
        rx.recv().map_err(|_| gone())?
    }

    fn on_change(&self, f: Box<dyn Fn() + Send>) {
        self.feed.subscribe(f);
    }

    fn set_retriever(&self, r: Arc<dyn Retriever>) {
        assert!(self.retriever.set(r).is_ok(), "向量检索已经装过了");
    }
}

impl Drop for Vault {
    /// 先停监听（unwatch 等到目录句柄真的关了才返回），再让写入线程退出并等它：
    /// 之后既没有扫描会再写这个库，SQLite 和笔记文件也都没人拿着，调用方马上删文件夹、重新打开都安全。
    fn drop(&mut self) {
        let _ = self.watch.unwatch(&self.notes);
        let _ = self.jobs.send(Job::Stop);
        if let Some(w) = self.writer.take() {
            let _ = w.join();
        }
    }
}
