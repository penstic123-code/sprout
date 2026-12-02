//! 写入核心（design/commands.md）：独占 SQLite 写连接和 Markdown 写入，单线程使用。
//! 线程和通道在 vault.rs；这里是同步的，所以测试可以让它在任意一步"崩溃"。

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use kb_domain::{link, Change, Id, Note, OpStatus, Operation, Relation, RelationKind, Snapshot, StoreError};
use rayon::prelude::*;
use rusqlite::Connection;

use crate::{
    err::{fail, is_transient, Res},
    feed::Feed,
    filename::Reserved,
    names::Names,
    attach_index, board_state, concept, embedding, extract, gist, index, maintain, map_state, md, op_log, persist, problems::Problems, recover::{self, Recovery}, reading, schema, settings::Settings, short_id, sql_state, updated_index, usage,
};

mod external;
mod write;

/// 写入流程做到哪一步就停（测试用来模拟崩溃；正常写入用 `Done`）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// 第 3 步之后：op_log（pending）和 SQLite 侧改动已提交，Markdown 还没写。
    Logged,
    /// 第 4 步中途：只写了前 n 个笔记文件。
    Files(usize),
    Done,
}

pub struct Core {
    conn: Connection,
    notes: PathBuf,
    rev: u64,
    snap: Snapshot,
    /// 笔记的文件、标题，和双链解析（重名不自动猜，见 names.rs）。
    names: Names,
    /// 撤销收编时还原出来的原文的哈希：scan 看到它们不再收编一遍（只在本次运行里有效）。
    published: Arc<Feed>,
    settings: Settings,
    recovery: Option<Recovery>,
    /// 向量表里已确认只剩这个模型的行：换了模型的第一批才清旧向量，之后每批不再扫全表。
    vector_model: Option<String>,
    /// 附件文字有变的卡（取完字、卡改了引用）：向量检索的后台线程取走重算（Store::take_attachment_dirty）。
    attach_dirty: Arc<Mutex<HashSet<Id>>>,
    /// 导入预定下的笔记文件名（filename.rs `Reserved`）。
    reserved: Reserved,
    /// 不挡使用的问题（problems.rs）：读不了的笔记、被隔离的写入。
    problems: Problems,
    /// 因暂时占用而没补完的 pending（版本号 → 试了几次、下次什么时候再试），只在本次运行里有效。
    retry: HashMap<u64, Retry>,
}

struct Retry {
    tries: u32,
    next: Instant,
}

/// 暂时性失败试满这么多次才报给界面。
const TRANSIENT_TRIES: u32 = 5;

pub fn db_path(vault: &Path) -> PathBuf {
    vault.join(".kb").join("kb.sqlite")
}

impl Core {
    pub fn open(vault: &Path) -> Res<Core> {
        let notes = vault.join(kb_domain::note::NOTES_DIR);
        fs::create_dir_all(&notes).and_then(|_| fs::create_dir_all(vault.join(".kb"))).map_err(fail)?;
        // write_atomic 在写和改名之间被强杀会留下 `*.md.tmp`：打开时顺手删掉。只删本进程启动前的（别的进程可能正在写），删不掉（杀毒软件占着）就留着。
        static STARTED: std::sync::OnceLock<std::time::SystemTime> = std::sync::OnceLock::new();
        let started = *STARTED.get_or_init(std::time::SystemTime::now);
        let mut has_notes = false;
        for e in fs::read_dir(&notes).map_err(fail)?.filter_map(|e| e.ok()) {
            let path = e.path();
            if path.to_string_lossy().ends_with(".md.tmp") {
                if e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < started) {
                    let _ = fs::remove_file(&path);
                }
            }
            has_notes |= path.extension().is_some_and(|x| x == "md");
        }
        let (conn, recovery) = recover::open(&db_path(vault), has_notes)?;
        configure(&conn)?;
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())).map_err(fail)?;
        schema::prepare(&conn)?;
        conn.execute_batch("INSERT OR IGNORE INTO meta VALUES('rev',0); INSERT OR IGNORE INTO meta VALUES('op_floor',0);").map_err(fail)?;
        recover::opened(&conn)?;
        let rev = meta_rev(&conn)?;
        let mut core = Core {
            conn,
            notes,
            rev,
            snap: Snapshot::default(),
            names: Names::default(),
            published: Arc::new(Feed::new(Snapshot::default())),
            settings: Settings::load(vault)?,
            recovery,
            vector_model: None,
            attach_dirty: Arc::default(),
            reserved: Reserved::default(),
            problems: Problems::default(),
            retry: HashMap::new(),
        };
        let rescan = core.rebuild()?;
        core.settle()?;
        // 软件关着时在别处新建的没有 id 的笔记要收编、复制出来的同 id 笔记要换 id。只有 rebuild 碰到读不懂的文件或副本时才可能有：
        // 其余文件刚读过、哈希都记下了，scan 再读一遍什么都不会做（十万篇时白读一遍要一两秒）。
        if rescan {
            core.scan()?;
        }
        Ok(core)
    }

    /// 这次打开时数据库坏了或丢了（白板位置、笔迹、会话、操作日志没了）。
    pub fn recovery(&self) -> Option<&Recovery> {
        self.recovery.as_ref()
    }

    /// `Store::claim_stem`：在写入线程上占名，和写文件不交错。
    pub fn claim_stem(&mut self, id: Id, title: &str) -> String {
        self.reserved.claim(&self.notes, id, title)
    }

    pub fn problems(&self) -> Problems {
        self.problems.clone()
    }

    pub fn attach_dirty(&self) -> Arc<Mutex<HashSet<Id>>> {
        self.attach_dirty.clone()
    }

    /// 写向量表（vault.rs 的写入线程调用）。
    pub fn put_vectors(&mut self, model: &str, put: &[kb_domain::BlockVec], remove: &[(Id, u32)]) -> Res<()> {
        self.txn(|s| {
            if s.vector_model.as_deref() != Some(model) {
                embedding::drop_other_models(&s.conn, model).map_err(fail)?;
            }
            embedding::put(&s.conn, model, put, remove).map_err(fail)
        })?;
        self.vector_model = Some(model.into());
        Ok(())
    }

    /// 写概念文字（vault.rs 的写入线程调用）：一个事务，不进操作日志。
    pub fn put_concepts(&mut self, put: &[(Id, u64, String, Vec<String>)], remove: &[Id]) -> Res<()> {
        self.txn(|s| concept::put(&s.conn, put, remove).map_err(fail))
    }

    /// 写要点（vault.rs 的写入线程调用）：一个事务，不进操作日志。
    pub fn put_gists(&mut self, put: &[(Id, u64, String, String)], remove: &[Id]) -> Res<()> {
        self.txn(|s| gist::put(&s.conn, put, remove).map_err(fail))
    }

    /// 写概念向量（vault.rs 的写入线程调用）。
    pub fn put_concept_vecs(&mut self, model: &str, put: &[(Id, u8, Vec<f32>)]) -> Res<()> {
        self.txn(|s| concept::put_vecs(&s.conn, model, put).map_err(fail))
    }

    /// 记一次模型请求的用量（vault.rs 的写入线程调用）。单条插入，不进操作日志，不另开事务。
    pub fn add_usage(&mut self, u: &kb_domain::Usage) -> Res<()> {
        usage::put(&self.conn, u).map_err(fail)
    }

    /// 一致地复制整个库到 `dest`（`VACUUM INTO`：读一个事务内的完整快照，WAL 里没合进主文件的内容也在，写入线程上跑所以不会有写到一半的事务）。
    pub fn backup_db(&mut self, dest: &std::path::Path) -> Res<()> {
        self.conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()]).map(drop).map_err(fail)
    }

    /// 给还没有号的 id 分配短编号（vault.rs 的写入线程调用）。
    pub fn short_ids(&mut self, ids: &[Id]) -> Res<Vec<u32>> {
        self.txn(|s| short_id::assign(&s.conn, ids).map_err(fail))
    }

    /// 每篇笔记真实的文件名（不带 `.md`）：vault.rs 的写入线程调用，名字簿只在这条线程上。
    pub fn file_stems(&self) -> HashMap<Id, String> {
        self.names.files().map(|(id, f)| (id, f.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default())).collect()
    }

    /// 记读到哪（vault.rs 的写入线程调用）：单条写入，不进操作日志。
    pub fn set_reading(&mut self, book: Id, position: &str) -> Res<()> {
        reading::set(&self.conn, book, position).map_err(fail)
    }

    /// 记地图镜头状态（vault.rs 的写入线程调用）：单条写入，不进操作日志。
    pub fn set_map_view(&mut self, view: &kb_domain::MapView) -> Res<()> {
        map_state::set(&self.conn, view).map_err(fail)
    }

    /// 一个 files/ 文件取完字（vault.rs 的写入线程调用）：有新文字就整份替换，再记下名字现在是哪份内容，一个事务。
    /// 引用这份内容的卡（按名字找，所以附件比卡后到、被原地替换都接得上）的附件全文跟着重写，
    /// 再通知订阅者（检索线程）：快照没变，但这些卡的可检索文字变了。
    pub fn put_extract(&mut self, name: &str, stamp: kb_domain::extract::FileStamp, hash: u64, pages: Option<&[kb_domain::extract::Page]>) -> Res<()> {
        let nodes = self.txn(|s| {
            if let Some(pages) = pages {
                extract::put(&s.conn, hash, pages).map_err(fail)?;
            }
            extract::put_file(&s.conn, name, stamp, hash).map_err(fail)?;
            let nodes = attach_index::nodes_of(&s.conn, hash).map_err(fail)?;
            nodes.iter().try_for_each(|&n| attach_index::fill(&s.conn, n).map_err(fail))?;
            Ok(nodes)
        })?;
        if !nodes.is_empty() {
            self.attach_dirty.lock().expect("附件脏表锁坏了").extend(nodes);
            self.published.notify();
        }
        Ok(())
    }

    /// 写入线程空闲时调用：归档旧操作、必要时 checkpoint。返回 true = 还有活。
    pub fn maintain(&mut self) -> Res<bool> {
        maintain::idle_step(&self.conn, &db_path(self.notes.parent().expect("notes 在知识库文件夹里")), &self.settings)
    }

    /// 关库前（写入线程退出时）调用：空闲页多就 VACUUM，最后记上正常关闭（下次打开不用整库检查，recover.rs）。
    pub fn before_close(&mut self) -> Res<()> {
        maintain::before_close(&self.conn, &self.settings)?;
        recover::closing(&self.conn)
    }

    pub fn published(&self) -> Arc<Feed> {
        self.published.clone()
    }

    /// 别处写过这个库：全局序号以 meta 表为准，落后了就重读全部状态。经 `Vault` 打开的库一个时刻只有一个进程（主人锁，owner.rs），
    /// 所以这里只接得到直接开 `Core` 的工具（崩溃演练、测试）的写入。
    /// 写入线程空闲时定期调用，写入前也调用一次。
    pub fn sync(&mut self) -> Res<()> {
        let rev = meta_rev(&self.conn)?;
        if rev != self.rev {
            self.rev = rev;
            self.rebuild()?;
        }
        Ok(())
    }

    /// 在一个事务里做 `f`；出错回滚。IMMEDIATE：一开始就拿写锁，
    /// 免得 WAL 下"先读后写"升级失败（那种失败不走 busy_timeout 的等待）。
    fn txn<T>(&mut self, f: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        self.conn.execute_batch("BEGIN IMMEDIATE").map_err(fail)?;
        match f(self) {
            Ok(v) => self.conn.execute_batch("COMMIT").map(|_| v).map_err(fail),
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    /// 从 Markdown 和 SQLite 读出全部状态。内存里的快照总是整篇重读；
    /// 索引表（node_index、edge_index、fts）只重写"戳"变了的笔记：戳 = 路径、内容哈希、双链解析结果。
    /// 解析结果在里面，所以同名笔记晚于链接出现时，下次打开会补上那条链接。
    /// 返回要不要接着 scan：有读不懂的 .md（可能是待收编的新笔记），或有同 id 的副本（scan 给它换新 id）。
    pub fn rebuild(&mut self) -> Res<bool> {
        self.snap = Snapshot { rev: self.rev, ..Snapshot::default() };
        self.names.clear();
        // 读不懂的文件（用户随手放的）跳过，不挡住启动。
        // 先登记全部标题再写索引，这样排在后面的笔记也能被前面的双链找到。
        // 读文件和解析并行做（十万篇时这是打开的大头），按文件名顺序收回来，后面的规则照旧按顺序走。
        let texts = self.note_texts()?;
        let total = texts.len();
        let read: Vec<(PathBuf, String, Note)> = texts
            .into_par_iter()
            .filter_map(|(path, text)| {
                match md::parse(&text, &stem(&path)) {
                    Ok(note) => Some((path, text, note)),
                    Err(e) => {
                        eprintln!("跳过读不懂的笔记 {}：{e}", path.display());
                        None
                    }
                }
            })
            .collect();
        let unparsed = read.len() < total;
        // 同一个 id 出现在几个文件里（用户复制了文件）：索引里记的那个文件是正本，只比文件名（知识库文件夹可能搬过）；
        // 索引里没记（索引被清空过）才按文件名先到先得。不能总是先到先得：副本名字排在前面时，重启后原文会被副本盖掉。
        let owners = index::paths(&self.conn).map_err(fail)?;
        let owns = |id: Id, path: &Path| owners.get(&id.to_string()).is_some_and(|p| Path::new(p).file_name() == path.file_name());
        let mut chosen: HashMap<Id, usize> = HashMap::new();
        let mut copies = false;
        for (i, (path, _, note)) in read.iter().enumerate() {
            let id = note.node.id;
            if chosen.contains_key(&id) {
                copies = true;
                if !owns(id, path) {
                    continue;
                }
            }
            chosen.insert(id, i);
        }
        let mut notes = Vec::new();
        for (i, (path, text, note)) in read.into_iter().enumerate() {
            if chosen[&note.node.id] == i {
                self.names.register(note.node.id, &note.node.title);
                self.names.set_file(note.node.id, path, kb_domain::fnv64(&text));
                notes.push(note);
            }
        }
        self.txn(|s| {
            let stored = index::stamps(&s.conn).map_err(fail)?;
            let live: HashSet<String> = notes.iter().map(|n| n.node.id.to_string()).collect();
            // 外部删掉的卡：索引和 updated 一起去掉（正常删卡由 absorb 去 updated；index::del 也用在重写上，不能顺带删它）
            for gone in stored.keys().filter(|k| !live.contains(*k)) {
                let id = gone.parse().expect("索引里的 id 是自己写的");
                index::del(&s.conn, id).map_err(fail)?;
                updated_index::del(&s.conn, id)?;
            }
            notes.into_iter().try_for_each(|n| s.put_note(n, &stored))?;
            updated_index::refill(&s.conn)
        })?;
        // 表里可能留着已不存在的卡（外部删了文件）：快照只认活着的。
        self.snap.updated = updated_index::load(&self.conn)?.into_iter().filter(|(id, _)| self.snap.nodes.contains_key(id)).collect();
        self.snap.instances = sql_state::instances(&self.conn)?;
        self.snap.regions = sql_state::regions(&self.conn)?.into_iter().map(|r| (r.id, r)).collect();
        self.snap.components = board_state::components(&self.conn)?.into_iter().map(|c| (c.id, c)).collect();
        self.snap.strokes = board_state::strokes(&self.conn)?.into_iter().map(|s| (s.id, s)).collect();
        self.snap.bends = board_state::bends(&self.conn)?.into_iter().map(|b| (b.id(), b)).collect();
        self.publish();
        Ok(unparsed || copies)
    }

    /// notes 文件夹里全部 .md 的内容，按文件名排序；读不了的跳过。并行读：十万篇时打开和扫描的大头是读文件。
    fn note_texts(&self) -> Res<Vec<(PathBuf, String)>> {
        let problems = &self.problems; // 只借这一个：Core 里的数据库连接不能跨线程
        Ok(self.note_files()?.into_par_iter().filter_map(|p| Some((p.clone(), read_note(problems, &p)?))).collect())
    }

    /// notes 文件夹里的全部 .md，按文件名排序。
    fn note_files(&self) -> Res<Vec<PathBuf>> {
        let mut files: Vec<PathBuf> = fs::read_dir(&self.notes)
            .map_err(fail)?
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .collect();
        files.sort();
        Ok(files)
    }

    pub fn apply(&mut self, op: &Operation) -> Res<u64> {
        self.apply_until(op, Step::Done)
    }

    pub fn apply_until(&mut self, op: &Operation, step: Step) -> Res<u64> {
        self.sync()?;
        if let Some(rev) = op_log::done_rev(&self.conn, &op.id)? {
            return Ok(rev);
        }
        self.settle()?;
        self.absorb_external(op)?;
        if op.expected_rev.is_some_and(|e| e != self.rev) {
            return Err(StoreError::Conflict { current: self.rev });
        }
        let rev = self.log(op)?;
        self.rev = rev;
        if step != Step::Logged {
            self.finish(rev, op, step)?;
        }
        Ok(rev)
    }

    /// 还 pending 的操作（启动时发现的，或上次第 4 步失败留下的）：重做第 4、5 步（design/commands.md）。
    /// 写入前也先做这一步：补不完的不能留着 pending，不然新操作改过的文件，重启时会被重放的旧 pending 写回去。
    /// 但一直补不完（文件名非法、磁盘不收）的也不能挡住全部后续写入和打开，否则库永远打不开：
    /// 标成 failed 隔离起来（记录和改动原样留在日志里），报给界面，继续。`finish` 失败时已按磁盘重读过快照。
    fn settle(&mut self) -> Res<()> {
        for rec in op_log::pending(&self.conn)? {
            if self.retry.get(&rec.rev).is_some_and(|r| Instant::now() < r.next) {
                continue; // 还在退避，先放着，不挡别的写入
            }
            // 更晚的操作已经写过的对象不再按旧内容补写（暂时占用的 pending 可能留到之后的写入、甚至重启后才补）：
            // 它们的最新状态由那些操作负责，所以补做总是收敛到最新。
            let later = op_log::keys_after(&self.conn, rec.rev)?;
            let mut op = rec.op;
            op.changes.retain(|c| !later.contains(&c.key()));
            match self.finish(rec.rev, &op, Step::Done) {
                Ok(()) => {
                    self.retry.remove(&rec.rev);
                }
                // 暂时占着：留着 pending，之后每次 settle 再试，间隔加倍到 30 秒；试满 TRANSIENT_TRIES 次还不行才报给界面。
                Err(e) if is_transient(&e) => {
                    let r = self.retry.entry(rec.rev).or_insert(Retry { tries: 0, next: Instant::now() });
                    r.tries += 1;
                    r.next = Instant::now() + Duration::from_secs(1 << r.tries.min(5)).min(Duration::from_secs(30));
                    if r.tries == TRANSIENT_TRIES {
                        self.problems.report(format!("有一次修改一直没能写进文件，还会再试（操作 {}）：{e}", op.id));
                    }
                }
                Err(e) => {
                    op_log::mark_rev(&self.conn, rec.rev, OpStatus::Failed)?;
                    self.problems.report(format!("有一次修改没能写进文件，已搁置（操作 {}）：{e}", op.id));
                }
            }
        }
        Ok(())
    }

    /// 第 3 步：一个事务里写 op_log（pending）和 SQLite 侧改动。
    fn log(&mut self, op: &Operation) -> Res<u64> {
        let rev = self.rev + 1;
        self.txn(|s| {
            // sync 之后、拿到写锁之前，别的进程可能又写了一次。
            let current = meta_rev(&s.conn)?;
            if current != s.rev {
                return Err(StoreError::Conflict { current });
            }
            op_log::insert(&s.conn, rev, op)?;
            for ch in &op.changes {
                persist::persist(&s.conn, ch)?;
            }
            for target in &op.undoes {
                op_log::mark_id(&s.conn, target, OpStatus::Undone)?;
            }
            s.conn.execute("UPDATE meta SET v=?1 WHERE k='rev'", [rev as i64]).map_err(fail)?;
            Ok(rev)
        })
    }

    /// 第 4、5 步：写 Markdown，然后在一个事务里标记完成、更新索引，再发布快照。重做时同样走这里，幂等。
    fn finish(&mut self, rev: u64, op: &Operation, step: Step) -> Res<()> {
        let limit = if let Step::Files(n) = step { Some(n) } else { None };
        let done = self.write_files(&op.changes, limit, !op.undoes.is_empty()).and_then(|all| {
            if all {
                self.txn(|s| {
                    op_log::mark_rev(&s.conn, rev, OpStatus::Done)?;
                    s.absorb(&op.changes, rev)
                })?;
            }
            Ok(all)
        });
        match done {
            Ok(true) => {
                self.snap.rev = self.rev;
                self.publish();
                Ok(())
            }
            Ok(false) => Ok(()),
            // 写到一半失败：pending 留着（下次写入或重启时补完）。第 3 步已经提交、rev 已经前进，
            // 快照和名字簿却还是旧的（absorb 可能只做了一半），按磁盘和库整个重读一遍，不然之后每条命令都 Conflict。
            Err(e) => self.rebuild().and(Err(e)),
        }
    }

    /// 返回 false 表示按 `limit` 提前停了（只写前 limit 篇）。`undo`：这是撤销操作；撤销收编 = 文件还原成补 id 之前的样子，而不是删掉。
    /// 先做删除（腾出文件名），再并行写改后的（write.rs）。
    fn write_files(&mut self, changes: &[Change], limit: Option<usize>, undo: bool) -> Res<bool> {
        let all: Vec<(&Option<Note>, &Option<Note>)> =
            changes.iter().filter_map(|c| if let Change::Note { before, after } = c { Some((before, after)) } else { None }).collect();
        let now = &all[..limit.unwrap_or(all.len()).min(all.len())];
        for (before, _) in now.iter().filter(|(_, a)| a.is_none()) {
            let id = before.as_ref().expect("删除必有改前").node.id;
            if let Some(old) = self.names.drop_file(id) {
                let original = if undo { fs::read_to_string(&old.path).ok().and_then(|t| md::unadopt(&t, id)) } else { None };
                match original {
                    Some(text) => {
                        write_atomic(&old.path, &text)?;
                        self.decline(&text, id)?;
                    }
                    None => remove(&old.path)?,
                }
            }
        }
        let after: Vec<&Note> = now.iter().filter_map(|(_, a)| a.as_ref()).collect();
        // 拒绝表整张读进来给并行写用；这次没有要写的笔记（只动白板、会话）就不读。
        let declined = if after.is_empty() { Default::default() } else { self.declined_set()? };
        for (id, target, text) in write::notes(&self.notes, &after, &declined, &self.reserved)? {
            if let Some(old) = self.names.drop_file(id).filter(|o| o.path != target) {
                // 大小写不敏感的磁盘上，只改大小写的新旧路径是同一个文件（写入已经落在它上面）：改名，不能删。
                if same_file(&old.path, &target) {
                    fs::rename(&old.path, &target).map_err(fail)?;
                } else {
                    remove(&old.path)?;
                }
            }
            self.names.set_file(id, target, kb_domain::fnv64(&text));
            self.reserved.release([id]);
        }
        Ok(now.len() == all.len())
    }

    /// 把改动并进内存快照和索引表。
    /// `rev`：这次操作的版本号，改到的笔记的 `updated` 记成它（删掉的笔记去掉）。
    fn absorb(&mut self, changes: &[Change], rev: u64) -> Res<()> {
        // 先一次去掉这次碰到的全部笔记（关系表只扫一遍：一千张一批时逐张扫是一千遍），再按顺序放回改后的。
        // 同一次操作里同一篇出现多次时只放最后一个。
        let mut last: HashMap<Id, usize> = HashMap::new();
        for (i, ch) in changes.iter().enumerate() {
            if let Change::Note { before, after } = ch {
                if let Some(id) = before.as_ref().or(after.as_ref()).map(|n| n.node.id) {
                    last.insert(id, i);
                }
            }
        }
        self.drop_notes(&last.keys().copied().collect())?;
        for (&id, &i) in &last {
            match &changes[i] {
                Change::Note { after: Some(_), .. } => {
                    updated_index::put(&self.conn, id, rev)?;
                    self.snap.updated.insert(id, rev);
                }
                _ => {
                    updated_index::del(&self.conn, id)?;
                    self.snap.updated.remove(&id);
                }
            }
        }
        // 再登记这次操作里所有笔记的标题：同一次操作里互相链接的笔记，不论先后都能连上。
        for (i, ch) in changes.iter().enumerate() {
            if let Change::Note { after: Some(n), .. } = ch {
                if last.get(&n.node.id) == Some(&i) {
                    self.names.register(n.node.id, &n.node.title);
                }
            }
        }
        for (i, ch) in changes.iter().enumerate() {
            match ch {
                Change::Note { after: Some(n), .. } if last.get(&n.node.id) == Some(&i) => self.put_note(n.clone(), &HashMap::new())?,
                Change::Note { .. } => {}
                // 实例、区域、组件、笔迹、弯法只在快照里，规则在 kb-domain（和命令层的 batch 共用一份）。
                Change::Instance { .. } | Change::Region { .. } | Change::Component { .. } | Change::Stroke { .. } | Change::Bend { .. } => self.snap.apply(ch),
                // 会话、消息、复习记录不进快照：写库在 log() 里已经做完。
                Change::Session { .. } | Change::Message { .. } | Change::Review { .. } => {}
            }
        }
        self.relink(changes)
    }

    /// 有标题出现、消失或改名：别的笔记里指向这些标题的双链，解析结果变了，重新入索引、补上或去掉引用关系。
    /// 不然悬空的链接要等下次打开才会连上。
    fn relink(&mut self, changes: &[Change]) -> Res<()> {
        let mut titles: HashSet<String> = HashSet::new();
        let mut touched: HashSet<Id> = HashSet::new();
        // 标题动过的笔记：指向它们的双链要重新解析。
        let mut moved: HashSet<Id> = HashSet::new();
        for ch in changes {
            if let Change::Note { before, after } = ch {
                touched.extend(before.iter().chain(after).map(|n| n.node.id));
                let (b, a) = (before.as_ref().map(|n| &n.node.title), after.as_ref().map(|n| &n.node.title));
                if b != a {
                    moved.extend(before.iter().chain(after).map(|n| n.node.id));
                    for t in b.into_iter().chain(a) {
                        titles.insert(t.clone());
                        titles.insert(kb_domain::note::file_stem(t));
                    }
                }
            }
        }
        if titles.is_empty() {
            return Ok(());
        }
        // 受影响的链接都在 edge_index 里：待选的（目标标题在 titles 里，现在可能解析得到）、
        // 已解析的（指向动过标题的笔记，或指向和它们同标题的笔记，重名后不再唯一）。不用解析全部正文。
        let mut dst = moved;
        dst.extend(titles.iter().flat_map(|t| self.names.with_title(t)));
        let mut stale = index::linkers(&self.conn, &titles, &dst).map_err(fail)?;
        stale.retain(|id| !touched.contains(id));
        let notes: Vec<Note> = stale.iter().map(|&id| self.note(id).expect("索引里有的笔记快照里也有")).collect();
        self.drop_notes(&stale)?;
        notes.into_iter().try_for_each(|n| self.put_note(n, &HashMap::new()))
    }

    fn drop_notes(&mut self, ids: &HashSet<Id>) -> Res<()> {
        for &id in ids {
            // put_note 只在有属性时登记，所以这里必须先清掉：属性被删光的笔记不能留着旧属性。
            self.snap.props.remove(&id);
            if let Some(old) = self.snap.nodes.remove(&id) {
                self.names.unregister(id, &old.title);
            }
            index::del(&self.conn, id).map_err(fail)?;
        }
        self.snap.relations.retain(|r| !ids.contains(&r.from));
        Ok(())
    }

    /// 双链的目标：每个不重复的 `[[目标]]` 配上解析出的笔记（None = 待选）。
    fn links(&self, note: &Note) -> Vec<(String, Option<Id>)> {
        let mut out: Vec<(String, Option<Id>)> = Vec::new();
        for t in link::titles(&note.node.body) {
            let to = self.names.resolve(t);
            if !out.iter().any(|(x, y)| x == t || (to.is_some() && *y == to)) {
                out.push((t.to_string(), to));
            }
        }
        out
    }

    /// 写入索引（戳和 `stored` 里的一样就跳过）并并进内存快照。
    fn put_note(&mut self, note: Note, stored: &HashMap<String, String>) -> Res<()> {
        let id = note.node.id;
        // 正常写入时在这里登记自己（drop_notes 刚把旧的去掉）；rebuild 时早登记过了。
        self.names.register(id, &note.node.title);
        let links = self.links(&note);
        let file = self.names.file(id);
        let path = file.map(|f| f.path.to_string_lossy().into_owned()).unwrap_or_default();
        let resolved: Vec<String> = links.iter().map(|l| l.1.map_or_else(String::new, |id| id.to_string())).collect();
        let stamp = format!("{:016x}", kb_domain::fnv64(&format!("{path}
{}
{}", file.map_or(0, |f| f.hash), resolved.join(","))));
        if stored.get(&id.to_string()) != Some(&stamp) {
            if index::put(&self.conn, &note, &path, &stamp, &links).map_err(fail)? {
                self.attach_dirty.lock().expect("附件脏表锁坏了").insert(id);
            }
        }
        let mut rels: Vec<Relation> = links.iter().filter_map(|l| l.1).map(|to| Relation::new(id, to, RelationKind::Reference)).collect();
        rels.extend(note.relations.iter().cloned());
        self.snap.relations.extend(rels);
        if !note.props.is_empty() {
            self.snap.props.insert(id, note.props);
        }
        self.snap.nodes.insert(id, note.node);
        Ok(())
    }

    fn publish(&self) {
        self.published.publish(self.snap.clone());
    }
}

/// 读一篇笔记文件。读不了（非 UTF-8、被占用、没权限）要报出来，不能当没有：库里的这篇会因此看不见，用户得知道原因。
/// 文件不在了不是问题（外部删除另有处理）。
fn read_note(problems: &Problems, path: &Path) -> Option<String> {
    match fs::read_to_string(path) {
        Ok(t) => Some(t),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                problems.report(format!("读不了笔记文件 {}：{e}", path.display()));
            }
            None
        }
    }
}

/// 先写临时文件再改名：读的人看到的要么是旧的、要么是新的。
fn write_atomic(path: &Path, text: &str) -> Res<()> {
    let tmp = path.with_extension("md.tmp");
    // sync_all 在改名之前：断电后不会留下改了名却没落盘的空文件。
    fs::File::create(&tmp).and_then(|mut f| f.write_all(text.as_bytes()).and_then(|_| f.sync_all())).and_then(|_| fs::rename(&tmp, path)).map_err(fail)
}

/// 删笔记文件。本来就没有算删成：重做第 4 步时上次可能已经删过，用户也可能先在外面删了。
/// 别的失败（被占用、没权限）报出来：不然库以为删了，文件还在，下次扫描又把它当成新笔记。
/// 两个路径指向同一个文件（按文件身份比，不按字节：Windows / macOS 默认大小写不敏感，`Note.md` 和 `note.md` 是一个文件）。
fn same_file(a: &Path, b: &Path) -> bool {
    same_file::is_same_file(a, b).unwrap_or(false)
}

fn remove(path: &Path) -> Res<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(fail(e)),
        _ => Ok(()),
    }
}

/// 文件名（无扩展名）。
fn stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// 每条连接都要的设置：外键默认是关的；跨进程抢锁时最多等 5 秒，而不是立即报错。
pub fn configure(c: &Connection) -> Res<()> {
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;").map_err(fail)
}

fn meta_rev(c: &Connection) -> Res<u64> {
    c.query_row("SELECT v FROM meta WHERE k='rev'", [], |r| r.get::<_, i64>(0)).map(|v| v as u64).map_err(fail)
}
