//! 一个来源 → 一串"单元"，每个单元是一张卡（或一张文件夹的主题卡）要交的几步命令（design/inbox.md 5.3、5.4）。
//! 构造时只读：走文件夹、读笔记、解析链接、判重、先定好每张卡的 id 和它在 notes/ 里的文件名；
//! 真正往 files/ 复制附件推迟到这个单元被拼进一批时（`steps`），取消了的就不复制。

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use kb_domain::{media, Id, Import, Snapshot, Status, Store};
use serde_json::{json, Value};

use crate::{
    links::{self, Link},
    note,
    tree::{Kind, Tree},
};

/// 几个来源共用的：预定的文件名、用掉的 id、库里已有的卡（判重用）。
pub struct Shared {
    stems: Stems,
    used: HashSet<Id>,
    /// 标题 → 库里这个标题的卡（去掉链接后正文的哈希）。主题卡不算：它们按文件夹另外认。
    existing: HashMap<String, Vec<(Id, u64)>>,
}

impl Shared {
    pub fn new(snap: &Snapshot, vault: &Path) -> Shared {
        let mut existing: HashMap<String, Vec<(Id, u64)>> = HashMap::new();
        for n in snap.nodes.values().filter(|n| !n.status.retired() && n.kind != TOPIC) {
            existing.entry(n.title.clone()).or_default().push((n.id, kb_domain::fnv64(&links::without_links(&n.body))));
        }
        Shared { stems: Stems { dir: vault.join(kb_domain::note::NOTES_DIR), taken: HashSet::new() }, used: snap.nodes.keys().copied().collect(), existing }
    }

    /// 同一篇（标题相同、去掉链接后的正文相同）已在库里：它的 id。
    fn twin(&self, title: &str, body: &str) -> Option<Id> {
        let h = kb_domain::fnv64(&links::without_links(body));
        self.existing.get(title)?.iter().find(|(_, x)| *x == h).map(|(id, _)| *id)
    }
}

/// 主题卡的 kind（和 kb-command `TOPIC_KIND` 同一个词；kb-import 不依赖命令层，这里只比字符串）。
const TOPIC: &str = "topic";

/// notes/ 是平的：同名笔记按存储的规则依次落在 `名.md`、`名 2.md`……（kb-store `filename::pick`）。
/// 导入先按同一条规则把名字占好，双链才能在建卡前就写成最终的 `[[名 2]]`。批次按单元顺序写入，所以预定的就是写下的。
struct Stems {
    dir: PathBuf,
    /// 小写：Windows 的文件名不分大小写。
    taken: HashSet<String>,
}

impl Stems {
    fn claim(&mut self, title: &str) -> String {
        let base = kb_domain::note::file_stem(title);
        for n in 1.. {
            let cand = if n == 1 { base.clone() } else { format!("{base} {n}") };
            if !self.taken.contains(&cand.to_lowercase()) && !self.dir.join(format!("{cand}.md")).exists() {
                self.taken.insert(cand.to_lowercase());
                return cand;
            }
        }
        unreachable!("无限序列")
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Unit {
    Entry(usize),
    Topic(usize),
}

/// 一个文件夹的主题卡。
struct Topic {
    title: String,
    id: Id,
    /// 库里已有同名的主题卡：认它，只补还没有的成员。
    reused: bool,
    entries: Vec<usize>,
    subs: Vec<usize>,
}

/// 一个文件的卡：先定好的 id、在本库里的双链目标；读出来的笔记。
struct Card {
    id: Id,
    /// 已在库里（重复导入）：不再建。
    twin: bool,
    link: String,
    note: Option<note::Source>,
    links: Vec<Link>,
}

pub struct Pipeline {
    tree: Tree,
    status: Status,
    cards: Vec<Option<Card>>,
    topics: Vec<Topic>,
    units: Vec<Unit>,
    /// 附件放进 files/ 后的名字（复制过一次就记住；None = 放不进）。
    copied: HashMap<usize, Option<String>>,
    /// 已经交出去（或本来就在库里）的卡：主题卡只连这些。
    made: HashSet<Id>,
}

impl Pipeline {
    pub fn new(source: &Path, status: Status, snap: &Snapshot, shared: &mut Shared) -> Result<Pipeline, String> {
        let tree = Tree::read(source)?;
        let n = tree.entries.len();
        // 先读笔记、解析链接：被笔记引用的附件跟着笔记走，不单独成卡。
        let mut notes: Vec<Option<(note::Source, Vec<Link>)>> = (0..n).map(|_| None).collect();
        let mut linked = vec![false; n];
        for (i, e) in tree.entries.iter().enumerate() {
            let text = match e.kind {
                Kind::Markdown | Kind::Text => fs::read_to_string(tree.path(i)).map_err(|err| format!("读不了 {}：{err}", e.rel))?,
                _ => continue,
            };
            let src = if e.kind == Kind::Markdown { note::read(&text) } else { note::Source { body: text, aliases: vec![], props: String::new(), id: None } };
            let found = if e.kind == Kind::Markdown { links::find(&tree, e.folder(), &src.body) } else { Vec::new() };
            for l in &found {
                linked[l.target] |= tree.entries[l.target].kind.attachment();
            }
            notes[i] = Some((src, found));
        }
        let mut cards: Vec<Option<Card>> = (0..n).map(|_| None).collect();
        let mut units = Vec::new();
        for (i, e) in tree.entries.iter().enumerate() {
            if linked[i] {
                continue;
            }
            let (src, found) = notes[i].take().map_or((None, Vec::new()), |(s, l)| (Some(s), l));
            let body = src.as_ref().map_or("", |s| s.body.as_str());
            let card = match shared.twin(e.stem(), body) {
                Some(id) => Card { id, twin: true, link: e.stem().to_string(), note: None, links: Vec::new() },
                None => {
                    let id = src.as_ref().and_then(|s| s.id).filter(|id| !shared.used.contains(id)).unwrap_or_else(|| born(&tree.path(i)));
                    shared.used.insert(id);
                    Card { id, twin: false, link: shared.stems.claim(e.stem()), note: src, links: found }
                }
            };
            cards[i] = Some(card);
            units.push(Unit::Entry(i));
        }
        let topics = topics(&tree, &cards, snap, shared);
        units.extend((0..topics.len()).map(Unit::Topic));
        Ok(Pipeline { tree, status, cards, topics, units, copied: HashMap::new(), made: HashSet::new() })
    }

    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// 这个单元要交的几步命令（batch 的 `commands`）；空 = 不用建（已在库里，或主题卡没有成员）。
    pub fn steps(&mut self, unit: Unit, store: &dyn Store) -> Vec<Value> {
        match unit {
            Unit::Entry(i) => self.entry(i, store),
            Unit::Topic(t) => self.topic(t),
        }
    }

    fn entry(&mut self, i: usize, store: &dyn Store) -> Vec<Value> {
        let card = self.cards[i].as_ref().expect("单元都有卡");
        self.made.insert(card.id);
        if card.twin {
            return Vec::new();
        }
        let (id, status) = (card.id.to_string(), self.status);
        let e = &self.tree.entries[i];
        let title = e.stem().to_string();
        let step = match e.kind {
            Kind::Markdown | Kind::Text => {
                let card = self.cards[i].as_ref().expect("单元都有卡");
                let src = card.note.as_ref().expect("笔记读过");
                let (tree, cards, copied) = (&self.tree, &self.cards, &mut self.copied);
                let body = links::rewrite(tree, &src.body, &card.links, |t| cards[t].as_ref().map(|c| c.link.clone()), |t| copy(tree, copied, store, t));
                json!({ "name": "create", "args": { "id": id, "title": title, "body": body, "status": status, "aliases": src.aliases, "props": src.props } })
            }
            Kind::Media(_) => json!({ "name": "attach", "args": { "id": id, "file": self.tree.path(i).to_string_lossy(), "status": status } }),
            Kind::Pdf => match copy(&self.tree, &mut self.copied, store, i) {
                // PDF 卡的正文是一行指向 files/ 的链接，文字是书名（这里是文件名；元数据里的书名要 PDFium，归 kb-reader）。
                Some(f) => json!({ "name": "create", "args": { "id": id, "title": title, "body": format!("[{}](<../{}/{f}>)\n", title.replace(['[', ']'], " ").trim(), media::FILES_DIR), "status": status } }),
                None => return Vec::new(),
            },
        };
        vec![step]
    }

    fn topic(&mut self, t: usize) -> Vec<Value> {
        let topic = &self.topics[t];
        let children: Vec<Id> = topic
            .entries
            .iter()
            .filter_map(|&i| self.cards[i].as_ref().map(|c| c.id))
            .chain(topic.subs.iter().map(|&s| self.topics[s].id))
            .filter(|id| self.made.contains(id))
            .collect();
        if children.is_empty() && !topic.reused {
            return Vec::new();
        }
        self.made.insert(topic.id);
        let from = topic.id.to_string();
        let mut steps = Vec::new();
        if !topic.reused {
            steps.push(json!({ "name": "create", "args": { "id": from, "title": topic.title, "kind": TOPIC, "status": Status::Draft } }));
        }
        steps.extend(children.iter().map(|c| json!({ "name": "connect", "args": { "from": from, "to": c.to_string(), "type": "child" } })));
        steps
    }
}

/// 文件夹 → 主题卡（design/inbox.md 5.4）：标题是文件夹名，成员是里面的卡和子文件夹的主题卡，草稿（整理之后可以改，都要用户确认）。
/// 来源根本身不建（它就是被导入的那个库），根下的 notes/、files/ 也不建。库里已有同名主题卡就认它，只补成员，所以同一个库导两次不会多出主题卡。
/// 深的在前：父文件夹的主题卡连子文件夹的主题卡时，后者已经建好。
fn topics(tree: &Tree, cards: &[Option<Card>], snap: &Snapshot, shared: &mut Shared) -> Vec<Topic> {
    let mut folders = tree.folders();
    // 来源根下的 notes/、files/ 是知识库（和导出，design/export.md）的布局，不是分类：导回导出的文件夹不多出"notes"主题卡。
    folders.retain(|f| f != kb_domain::note::NOTES_DIR && f != media::FILES_DIR);
    folders.sort_by_key(|f| std::cmp::Reverse(f.matches('/').count()));
    let mut out: Vec<Topic> = Vec::new();
    for f in &folders {
        let title = f.rsplit('/').next().unwrap_or(f).to_string();
        let have = snap.nodes.values().find(|n| n.kind == TOPIC && n.title == title && !n.status.retired()).map(|n| n.id);
        let members: HashSet<Id> = have.map(|h| snap.members(h).collect()).unwrap_or_default();
        let id = have.unwrap_or_else(|| {
            shared.stems.claim(&title);
            born(&tree.root.join(f))
        });
        let entries = (0..tree.entries.len()).filter(|&i| tree.entries[i].folder() == f && cards[i].as_ref().is_some_and(|c| !members.contains(&c.id))).collect();
        // 子文件夹更深，排在前面，已经在 out 里。
        let subs = (0..out.len()).filter(|&s| folders[s].rsplit_once('/').map(|(p, _)| p) == Some(f.as_str()) && !members.contains(&out[s].id)).collect();
        out.push(Topic { title, id, reused: have.is_some(), entries, subs });
    }
    out
}

/// 没有 ULID 的文件按它的创建时间和修改时间里早的那个生成 id（design/inbox.md 5.3），"时间"视图里旧笔记排在它当初写的日子。
fn born(path: &Path) -> Id {
    let m = fs::metadata(path).ok();
    let t = m.and_then(|m| [m.created().ok(), m.modified().ok()].into_iter().flatten().min()).unwrap_or_else(SystemTime::now);
    Id(ulid::Ulid::from_datetime(t).0)
}

/// 附件放进 files/（`Store::import_file`，全程序唯一的入口；同名同内容复用），每个只放一次。放不进的链接原样留着。
fn copy(tree: &Tree, copied: &mut HashMap<usize, Option<String>>, store: &dyn Store, i: usize) -> Option<String> {
    copied
        .entry(i)
        .or_insert_with(|| {
            store.import_file(Import::Path(&tree.path(i))).map_err(|e| eprintln!("导入附件 {} 失败：{e}", tree.entries[i].rel)).ok()
        })
        .clone()
}
