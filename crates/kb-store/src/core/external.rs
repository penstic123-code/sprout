//! 外部修改（commands.md 4.2 末段）：用户在别的编辑器里改、建、删、改名了 notes/ 下的文件。
//! 对照名字簿里记的"最近看到的内容哈希"算出 Change，作为 actor = external 的操作走同一条写入路径，
//! 所以进操作日志、能撤销。自己写的文件哈希和记的一样，自然被忽略。

use std::{collections::{BTreeMap, HashSet}, fs, path::PathBuf};

use kb_domain::{link, Actor, Change, Id, Note, Operation};

use rusqlite::params;

use super::{write_atomic, Core};
use crate::{err::{fail, Res}, md};

impl Core {
    /// 撤销收编后记下原文哈希和当时补的 id，之后不再收编；存库，重启也记得。
    pub(super) fn decline(&self, text: &str, id: Id) -> Res<()> {
        self.conn.execute("INSERT OR IGNORE INTO declined VALUES(?1,?2)", params![kb_domain::fnv64(text) as i64, id.to_string()]).map_err(fail)?;
        Ok(())
    }

    /// 全部拒绝过的（原文哈希，id）：并行写文件时（write.rs）不能共用数据库连接，先取成一张表。
    pub(super) fn declined_set(&self) -> Res<HashSet<(i64, Id)>> {
        let mut st = self.conn.prepare("SELECT hash, id FROM declined").map_err(fail)?;
        let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map_err(fail)?;
        rows.map(|r| {
            let (h, id) = r.map_err(fail)?;
            Ok((h, id.parse().map_err(|_| fail("declined 里的 id 是自己写的"))?))
        })
        .collect()
    }

    pub(super) fn is_declined(&self, text: &str) -> bool {
        self.conn.query_row("SELECT 1 FROM declined WHERE hash=?1", [kb_domain::fnv64(text) as i64], |_| Ok(())).is_ok()
    }

    /// 扫一遍 notes/ 全部文件，有外部改动就记成一次操作。返回有没有记。只在启动和监听丢了事件时用。
    pub fn scan(&mut self) -> Res<bool> {
        self.sync()?;
        let texts = self.note_texts()?;
        self.scan_texts(texts, None)
    }

    /// 写文件前的核对：这次操作要改的笔记，磁盘上的内容哈希和名字簿记的不一样 = 外部改动还在等监听的静默期，
    /// 写下去会盖掉它。先把它们收成一次外部操作（rev 前进），本次操作的 `expected_rev` 对不上就按冲突让调用方重新规划。
    pub(super) fn absorb_external(&mut self, op: &Operation) -> Res<()> {
        if op.actor == Actor::External {
            return Ok(());
        }
        // 改和删都要核对（删掉一个刚被外部改过的文件同样丢内容）。
        let mut stale: HashSet<PathBuf> = HashSet::new();
        let mut unreadable: Vec<String> = Vec::new();
        for c in &op.changes {
            let Change::Note { before, after } = c else { continue };
            let Some(f) = after.as_ref().or(before.as_ref()).and_then(|n| self.names.file(n.node.id)) else { continue };
            match fs::read_to_string(&f.path) {
                Ok(t) if kb_domain::fnv64(&t) != f.hash => {
                    stale.insert(f.path.clone());
                }
                Ok(_) => {}
                // 文件没了：外部删除，不算改动，沿用原来的处理。
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                // 读不了（用户用 GBK 等存的、被占用）：不知道里面是什么，当成已变，不写、不删。
                Err(e) => unreadable.push(format!("{}：{e}", f.path.display())),
            }
        }
        if let Some(first) = unreadable.first() {
            let msg = format!("笔记文件读不了，这次修改没有写进去（怕盖掉你在外面存的内容）：{first}");
            self.problems.report(msg.clone());
            return Err(fail(msg));
        }
        if !stale.is_empty() {
            self.scan_paths(&stale)?;
        }
        Ok(())
    }

    /// 只看监听给出的这些路径（文件名对得上 notes/ 下的 .md；写文件时的 .md.tmp 等别的路径忽略）：
    /// 一次保存只读一篇，不重读全库。路径上的文件没了就按删除处理。
    pub fn scan_paths(&mut self, paths: &HashSet<PathBuf>) -> Res<bool> {
        self.sync()?;
        let mut files: Vec<PathBuf> = paths
            .iter()
            .filter(|p| p.extension().is_some_and(|e| e == "md"))
            .filter_map(|p| Some(self.notes.join(p.file_name()?)))
            .collect();
        files.sort();
        files.dedup();
        let texts = files.iter().filter_map(|p| Some((p.clone(), super::read_note(&self.problems, p)?))).collect();
        self.scan_texts(texts, Some(&files))
    }

    /// `texts`：要看的文件；`only`：只看这些路径时，"文件没了"也只查它们（全扫时查名字簿里的全部）。
    fn scan_texts(&mut self, texts: Vec<(PathBuf, String)>, only: Option<&[PathBuf]>) -> Res<bool> {
        let mut seen: HashSet<Id> = HashSet::new();
        let mut edits: BTreeMap<Id, Note> = BTreeMap::new();
        for (path, mut text) in texts {
            // 文件和内容都和名字簿记的一样（打开时绝大多数是这样）：不用解析。
            if let Some(id) = self.names.unchanged(&path, kb_domain::fnv64(&text)) {
                seen.insert(id);
                continue;
            }
            // 读不懂的（编辑器写到一半、frontmatter 暂时坏了）跳过，下次事件再看。
            let stem = super::stem(&path);
            let mut note = match md::parse(&text, &stem) {
                Ok(n) => n,
                // 没有 id 的新文件（用户在 Obsidian 里新建的）：补上 id，正文不动。
                // 补不了的（写到一半、frontmatter 坏了）和刚被撤销收编的，跳过，下次事件再看。
                Err(_) => {
                    if self.is_declined(&text) {
                        continue;
                    }
                    let Some(adopted) = md::adopt(&text, Id(ulid::Ulid::generate().0)) else { continue };
                    write_atomic(&path, &adopted)?;
                    text = adopted;
                    md::parse(&text, &stem).expect("刚补好 id")
                }
            };
            let mut id = note.node.id;
            let mut known = self.names.file(id);
            // 原文件还在、这是另一个同 id 的文件：用户复制的。正本不动，副本换一个新 id、当新笔记收进来，
            // 不然它不进库，重启时谁是正本也说不准（rebuild 按索引里记的路径认正本）。
            let copy = known.is_some_and(|f| f.path != path && f.path.exists() && !super::same_file(&f.path, &path)) || seen.contains(&id);
            if copy {
                text = md::reid(&text, Id(ulid::Ulid::generate().0)).expect("解析出了 id 就有 id 行");
                write_atomic(&path, &text)?;
                note = md::parse(&text, &stem).expect("刚换好 id");
                id = note.node.id;
                known = None;
            }
            seen.insert(id);
            let hash = kb_domain::fnv64(&text);
            if known.is_some_and(|f| f.path == path && f.hash == hash) {
                continue;
            }
            // 同 id 出现在新路径（原文件没了 = 改名；原文件还在 = 副本）：文件名就是标题（data.md）。
            if (copy || known.is_some_and(|f| f.path != path)) && kb_domain::note::file_stem(&note.node.title) != stem {
                note.node.title = stem;
            }
            if self.note(id).as_ref() == Some(&note) {
                self.names.set_file(id, path, hash); // 只是排版变了，内容没变
            } else {
                edits.insert(id, note);
            }
        }
        // 文件没了（路径不存在，也没在别处出现）：删除。读不懂但还在的不算。
        let gone: Vec<Id> = self.names.files().filter(|(id, f)| !seen.contains(id) && only.is_none_or(|o| o.contains(&f.path)) && !f.path.exists()).map(|(id, _)| id).collect();
        self.rewrite_links(&mut edits);

        let mut changes: Vec<Change> = edits.into_iter().map(|(id, n)| Change::Note { before: self.note(id), after: Some(n) }).collect();
        // 这篇在白板上的实例一起去掉（规则在 Snapshot::removal）。
        for id in gone {
            changes.extend(self.snap.removal(id));
        }
        if changes.is_empty() {
            return Ok(false);
        }
        let id = format!("external-{}", self.rev + 1);
        self.apply(&Operation { id, actor: Actor::External, session: None, expected_rev: None, undoes: Vec::new(), changes })?;
        Ok(true)
    }

    /// 标题变了的笔记：指向旧标题的双链改成新标题（和软件里改标题一样，data.md），
    /// 被改的笔记并进同一次操作。只改"原来确实指向它"的链接。
    fn rewrite_links(&self, edits: &mut BTreeMap<Id, Note>) {
        let renames: Vec<(String, String)> = edits
            .iter()
            .filter_map(|(id, n)| {
                let old = self.snap.nodes.get(id)?;
                (old.title != n.node.title && self.names.resolve(&old.title) == Some(*id)).then(|| (old.title.clone(), n.node.title.clone()))
            })
            .collect();
        if renames.is_empty() {
            return;
        }
        let ids: Vec<Id> = self.snap.nodes.keys().chain(edits.keys()).copied().collect::<HashSet<_>>().into_iter().collect();
        for id in ids {
            let Some(mut note) = edits.get(&id).cloned().or_else(|| self.note(id)) else { continue };
            let mut changed = false;
            for (old, new) in &renames {
                if let Some(body) = link::rename(&note.node.body, old, new) {
                    note.node.body = body;
                    changed = true;
                }
            }
            if changed {
                edits.insert(id, note);
            }
        }
    }

    /// 快照里的整篇笔记（规则在 `Snapshot::note`）。
    pub(super) fn note(&self, id: Id) -> Option<Note> {
        self.snap.note(id)
    }
}
