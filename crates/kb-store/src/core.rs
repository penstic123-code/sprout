//! 写入核心（plan.md 4.2）：独占 SQLite 写连接和 Markdown 写入，单线程使用。
//! 线程和通道在 vault.rs；这里是同步的，所以测试可以让它在任意一步"崩溃"。

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use kb_domain::{link, Change, Id, Node, Note, OpStatus, Operation, Relation, RelationKind, Snapshot, StoreError};
use rusqlite::Connection;

use crate::{
    err::{fail, Res},
    feed::Feed,
    filename, index, md, op_log, schema, sql_state,
};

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
    paths: HashMap<Id, PathBuf>,
    /// 标题 -> 用了这个标题的笔记。只有恰好一篇时双链才解析得出来：重名不自动猜（plan.md 3.2）。
    titles: HashMap<String, Vec<Id>>,
    published: Arc<Feed>,
}

pub fn db_path(vault: &Path) -> PathBuf {
    vault.join(".kb").join("kb.sqlite")
}

impl Core {
    pub fn open(vault: &Path) -> Res<Core> {
        let notes = vault.join("notes");
        fs::create_dir_all(&notes).and_then(|_| fs::create_dir_all(vault.join(".kb"))).map_err(fail)?;
        let conn = Connection::open(db_path(vault)).map_err(fail)?;
        configure(&conn)?;
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(())).map_err(fail)?;
        conn.execute_batch(schema::SQL).map_err(fail)?;
        conn.execute("INSERT OR IGNORE INTO meta VALUES('rev',0)", []).map_err(fail)?;
        let rev = meta_rev(&conn)?;
        let mut core = Core {
            conn,
            notes,
            rev,
            snap: Snapshot::default(),
            paths: HashMap::new(),
            titles: HashMap::new(),
            published: Arc::new(Feed::new(Snapshot::default())),
        };
        core.rebuild()?;
        // 启动时发现 pending 操作：重做第 4、5 步（plan.md 4.2）。
        for rec in op_log::pending(&core.conn)? {
            core.finish(rec.rev, &rec.op.changes, Step::Done)?;
        }
        Ok(core)
    }

    pub fn published(&self) -> Arc<Feed> {
        self.published.clone()
    }

    /// 别的进程（kb-cli、另一个窗口）写过这个库：全局序号以 meta 表为准，落后了就重读全部状态。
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

    /// 清空索引，从 Markdown 和 SQLite 重新读出全部状态。
    pub fn rebuild(&mut self) -> Res<()> {
        let mut files: Vec<PathBuf> = fs::read_dir(&self.notes)
            .map_err(fail)?
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .collect();
        files.sort();
        self.snap = Snapshot { rev: self.rev, ..Snapshot::default() };
        self.paths.clear();
        self.titles.clear();
        // 读不懂的文件（用户随手放的）跳过，不挡住启动。
        // 同一个 id 出现在两个文件里（用户复制了文件）：只认排在前面的那个。
        // 先登记全部标题再写索引，这样排在后面的笔记也能被前面的双链找到。
        let mut notes = Vec::new();
        for path in files {
            let Some(note) = fs::read_to_string(&path).ok().and_then(|t| md::parse(&t).ok()) else { continue };
            if self.paths.insert(note.node.id, path).is_none() {
                self.titles.entry(note.node.title.clone()).or_default().push(note.node.id);
                notes.push(note);
            }
        }
        self.txn(|s| {
            index::clear(&s.conn).map_err(fail)?;
            notes.into_iter().try_for_each(|n| s.put_note(n))
        })?;
        self.snap.instances = sql_state::instances(&self.conn)?;
        self.snap.regions = sql_state::regions(&self.conn)?.into_iter().map(|r| (r.id, r)).collect();
        self.publish();
        Ok(())
    }

    pub fn apply(&mut self, op: &Operation) -> Res<u64> {
        self.apply_until(op, Step::Done)
    }

    pub fn apply_until(&mut self, op: &Operation, step: Step) -> Res<u64> {
        self.sync()?;
        if let Some(done) = op_log::get(&self.conn, &op.id)? {
            return Ok(done.rev);
        }
        if op.expected_rev.is_some_and(|e| e != self.rev) {
            return Err(StoreError::Conflict { current: self.rev });
        }
        let rev = self.log(op)?;
        self.rev = rev;
        if step != Step::Logged {
            self.finish(rev, &op.changes, step)?;
        }
        Ok(rev)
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
                sql_state::put(&s.conn, ch)?;
            }
            if let Some(target) = &op.undoes {
                op_log::mark_id(&s.conn, target, OpStatus::Undone)?;
            }
            s.conn.execute("UPDATE meta SET v=?1 WHERE k='rev'", [rev as i64]).map_err(fail)?;
            Ok(rev)
        })
    }

    /// 第 4、5 步：写 Markdown，然后在一个事务里标记完成、更新索引，再发布快照。重做时同样走这里，幂等。
    fn finish(&mut self, rev: u64, changes: &[Change], step: Step) -> Res<()> {
        let limit = if let Step::Files(n) = step { Some(n) } else { None };
        if !self.write_files(changes, limit)? {
            return Ok(());
        }
        self.txn(|s| {
            op_log::mark_rev(&s.conn, rev, OpStatus::Done)?;
            s.absorb(changes)
        })?;
        self.snap.rev = self.rev;
        self.publish();
        Ok(())
    }

    /// 返回 false 表示按 `limit` 提前停了。
    fn write_files(&mut self, changes: &[Change], limit: Option<usize>) -> Res<bool> {
        let notes = changes.iter().filter_map(|c| if let Change::Note { before, after } = c { Some((before, after)) } else { None });
        let mut written = 0;
        for (before, after) in notes {
            if limit == Some(written) {
                return Ok(false);
            }
            written += 1;
            match after {
                Some(note) => {
                    let id = note.node.id;
                    let target = filename::pick(&self.notes, id, &note.node.title);
                    let tmp = target.with_extension("md.tmp");
                    fs::write(&tmp, md::render(note)).and_then(|_| fs::rename(&tmp, &target)).map_err(fail)?;
                    if let Some(old) = self.paths.insert(id, target.clone()).filter(|o| *o != target) {
                        let _ = fs::remove_file(old);
                    }
                }
                None => {
                    let id = before.as_ref().expect("删除必有改前").node.id;
                    if let Some(old) = self.paths.remove(&id) {
                        let _ = fs::remove_file(old);
                    }
                }
            }
        }
        Ok(true)
    }

    /// 把改动并进内存快照和索引表。
    fn absorb(&mut self, changes: &[Change]) -> Res<()> {
        // 先登记这次操作里所有笔记的标题：同一次操作里互相链接的笔记，不论先后都能连上。
        for ch in changes {
            if let Change::Note { after: Some(n), .. } = ch {
                self.register(n.node.id, &n.node.title);
            }
        }
        for ch in changes {
            match ch {
                Change::Note { before, after } => {
                    if let Some(id) = before.as_ref().or(after.as_ref()).map(|n| n.node.id) {
                        self.drop_note(id)?;
                    }
                    if let Some(n) = after {
                        self.put_note(n.clone())?;
                    }
                }
                Change::Instance { before, after } => {
                    let id = before.as_ref().or(after.as_ref()).expect("改前改后至少有一个").id;
                    self.snap.instances.retain(|i| i.id != id);
                    if let Some(i) = after {
                        let at = self.snap.instances.partition_point(|x| x.id < i.id);
                        self.snap.instances.insert(at, i.clone());
                    }
                }
                Change::Region { before, after } => {
                    if let Some(b) = before {
                        self.snap.regions.remove(&b.id);
                    }
                    if let Some(r) = after {
                        self.snap.regions.insert(r.id, r.clone());
                    }
                }
            }
        }
        Ok(())
    }

    fn drop_note(&mut self, id: Id) -> Res<()> {
        if let Some(old) = self.snap.nodes.remove(&id) {
            if let Some(v) = self.titles.get_mut(&old.title) {
                v.retain(|x| *x != id);
            }
        }
        self.snap.relations.retain(|r| r.from != id);
        index::del(&self.conn, id).map_err(fail)
    }

    /// 双链按标题解析：写入这一刻能找到的就连上。之后才建的同名笔记要等下次重建才连上。
    fn put_note(&mut self, note: Note) -> Res<()> {
        let Node { id, title, body, .. } = &note.node;
        // rebuild 时标题已全部登记；正常写入时在这里登记自己（drop_note 刚把旧的去掉）。
        self.register(*id, title);
        let mut rels: Vec<Relation> = Vec::new();
        for t in link::titles(body) {
            let to = match self.titles.get(t).map(Vec::as_slice) {
                Some([only]) => Some(*only),
                _ => None,
            };
            if let Some(to) = to.filter(|to| !rels.iter().any(|r| r.to == *to)) {
                rels.push(Relation { from: *id, to, kind: RelationKind::Reference });
            }
        }
        rels.extend(note.relations.iter().cloned());
        let path = self.paths.get(id).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        index::put(&self.conn, &note, &path).map_err(fail)?;
        self.snap.relations.extend(rels);
        self.snap.nodes.insert(*id, note.node);
        Ok(())
    }

    fn register(&mut self, id: Id, title: &str) {
        let same = self.titles.entry(title.to_string()).or_default();
        if !same.contains(&id) {
            same.push(id);
        }
    }

    fn publish(&self) {
        self.published.publish(self.snap.clone());
    }
}

/// 每条连接都要的设置：外键默认是关的；跨进程抢锁时最多等 5 秒，而不是立即报错。
pub fn configure(c: &Connection) -> Res<()> {
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;").map_err(fail)
}

fn meta_rev(c: &Connection) -> Res<u64> {
    c.query_row("SELECT v FROM meta WHERE k='rev'", [], |r| r.get::<_, i64>(0)).map(|v| v as u64).map_err(fail)
}
