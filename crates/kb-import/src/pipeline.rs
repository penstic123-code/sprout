//! 一个来源 → 一串"单元"，每个单元是一张卡（或一张文件夹的主题卡）要交的几步命令（design/inbox.md 5.3、5.4）。
//! 构造时只读：走文件夹、读笔记、解析链接、判重、先定好每张卡的 id 和它在 notes/ 里的文件名；
//! 真正往 files/ 复制附件推迟到这个单元被拼进一批时（`steps`），取消了的就不复制；复制只有这一条路（导入线程上的 `Store::import_file`），
//! 图片、音频、视频、PDF 都是放好之后交 `create`，命令线程上不复制大文件。
//! 对话导出（`Kind::Json`，chat.rs 按内容认）一个文件出好几张卡：每段对话一个单元（`Unit::Chat`），一律是草稿（是要每日整理摘成卡的原始材料），
//! 原文件也放进 files/、正文末尾一行链到它（原始材料保留）。认不出的 `.json`：在文件夹里跳过，单独导入就报错（投递口里的就留在原处）。
//! 文件夹的主题卡不是单独的单元：成员的单元里带着"必要时先建主题卡、再连成员"，所以一批里的成员总连着它们的主题卡，中途取消文件夹结构也是全的。

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    time::SystemTime,
};

use kb_domain::{media, Id, Import, Snapshot, Status, Store};
use serde_json::{json, Value};

use crate::{
    chat,
    links::{self, Link},
    note,
    tree::{Kind, Tree},
};

/// 几个来源共用的：这次新用掉的 id、库里已有的卡（判重用）。文件名不在这里算：由存储预定（`Store::claim_stem`）。
pub struct Shared {
    /// 这次预定给新卡的 id（库里已有的 id 看快照）。
    used: HashSet<Id>,
    /// 标题 → 库里这个标题的卡。主题卡不算：它们按文件夹另外认。只按标题建索引，正文哈希到判重时才对同标题的几张现算。
    existing: HashMap<String, Vec<Id>>,
}

impl Shared {
    pub fn new(snap: &Snapshot) -> Shared {
        let mut existing: HashMap<String, Vec<Id>> = HashMap::new();
        for n in snap.nodes.values().filter(|n| !n.status.retired() && n.kind != TOPIC) {
            existing.entry(n.title.clone()).or_default().push(n.id);
        }
        Shared { used: HashSet::new(), existing }
    }

    /// 同一篇（标题相同、去掉链接后的正文相同）已在库里：它的 id。
    fn twin(&self, snap: &Snapshot, title: &str, body: &str) -> Option<Id> {
        let h = kb_domain::fnv64(&links::without_links(body));
        self.existing.get(title)?.iter().copied().find(|id| kb_domain::fnv64(&links::without_links(&snap.nodes[id].body)) == h)
    }
}

/// 主题卡的 kind（和 kb-command `TOPIC_KIND` 同一个词；kb-import 不依赖命令层，这里只比字符串）。
const TOPIC: &str = "topic";

/// 一个文件夹的主题卡。
struct Topic {
    title: String,
    id: Id,
    /// 库里已有同名的主题卡：认它，只补还没有的成员。
    reused: bool,
    /// 它该连到的上级主题卡（上级文件夹有主题卡、且还没把它当成员）。
    parent: Option<usize>,
    /// 已经交出（建好了、或本来就在库里）。
    open: bool,
}

/// 一个文件的卡：先定好的 id、在本库里的双链目标；读出来的笔记。
struct Card {
    id: Id,
    /// 已在库里（重复导入）：不再建。
    twin: bool,
    link: String,
    /// 要连进哪张主题卡（所在文件夹的；已经是它的成员就没有）。
    join: Option<usize>,
    note: Option<note::Source>,
    links: Vec<Link>,
}

/// 一个单元：一个文件的卡（`tree.entries` 的下标），或对话导出里的一段对话（`Pipeline::chats` 的下标）。
#[derive(Clone, Copy, Debug)]
pub enum Unit {
    File(usize),
    Chat(usize),
}

/// 一段对话的卡：先定好的 id、出自哪个导出文件（复制原文件、链回它）。
struct Chat {
    id: Id,
    /// 已在库里（同标题、同正文）：不再建。
    twin: bool,
    entry: usize,
    title: String,
    body: String,
}

pub struct Pipeline {
    tree: Tree,
    status: Status,
    cards: Vec<Option<Card>>,
    chats: Vec<Chat>,
    topics: Vec<Topic>,
    units: Vec<Unit>,
    /// 附件放进 files/ 后的名字（复制过一次就记住；None = 放不进）。
    copied: HashMap<usize, Option<String>>,
    /// 来源只是一个文件时，调用方已经读进来的字节（投递口读过一遍算操作 id）：读文字、复制附件都用它，不再读第二遍。
    preread: Option<Vec<u8>>,
}

impl Pipeline {
    pub fn new(source: &Path, status: Status, snap: &Snapshot, shared: &mut Shared, store: &dyn Store, preread: Option<Vec<u8>>) -> Result<Pipeline, String> {
        let tree = Tree::read(source)?;
        let single = tree.entries.len() == 1 && tree.path(0) == source;
        let preread = preread.filter(|_| single);
        let n = tree.entries.len();
        // 先读笔记、解析链接：被笔记引用的附件跟着笔记走，不单独成卡。
        let mut notes: Vec<Option<(note::Source, Vec<Link>)>> = (0..n).map(|_| None).collect();
        let mut linked = vec![false; n];
        let mut convs: Vec<Vec<chat::Conversation>> = (0..n).map(|_| Vec::new()).collect();
        for (i, e) in tree.entries.iter().enumerate() {
            let text = match (e.kind, &preread) {
                (Kind::Markdown | Kind::Text | Kind::Json, Some(data)) => String::from_utf8(data.clone()).map_err(|err| format!("读不了 {}：{err}", e.rel))?,
                (Kind::Markdown | Kind::Text | Kind::Json, None) => fs::read_to_string(tree.path(i)).map_err(|err| format!("读不了 {}：{err}", e.rel))?,
                _ => continue,
            };
            if e.kind == Kind::Json {
                match chat::read(&text) {
                    Some(c) => convs[i] = c,
                    None if single => return Err(format!("认不出 {}：不是 ChatGPT 或 Claude 的对话导出", e.rel)),
                    None => {}
                }
                continue;
            }
            let src = if e.kind == Kind::Markdown { note::read(&text) } else { note::Source { body: text, aliases: vec![], props: String::new(), id: None } };
            let found = if e.kind == Kind::Markdown { links::find(&tree, e.folder(), &src.body) } else { Vec::new() };
            for l in &found {
                linked[l.target] |= tree.entries[l.target].kind.attachment();
            }
            notes[i] = Some((src, found));
        }
        let mut cards: Vec<Option<Card>> = (0..n).map(|_| None).collect();
        let mut chats = Vec::new();
        let mut units = Vec::new();
        for (i, e) in tree.entries.iter().enumerate() {
            if e.kind == Kind::Json {
                for c in std::mem::take(&mut convs[i]) {
                    let body = c.body();
                    let twin = shared.twin(snap, &c.title, &body);
                    let id = match twin {
                        Some(id) => id,
                        None => {
                            let id = c.at.map_or_else(|| born(&tree.path(i)), |t| Id(ulid::Ulid::from_datetime(t).0));
                            shared.used.insert(id);
                            store.claim_stem(id, &c.title).map_err(|err| err.to_string())?;
                            id
                        }
                    };
                    units.push(Unit::Chat(chats.len()));
                    chats.push(Chat { id, twin: twin.is_some(), entry: i, title: c.title, body });
                }
                continue;
            }
            if linked[i] {
                continue;
            }
            let (src, found) = notes[i].take().map_or((None, Vec::new()), |(s, l)| (Some(s), l));
            let body = src.as_ref().map_or("", |s| s.body.as_str());
            let card = match shared.twin(snap, e.stem(), body) {
                Some(id) => Card { id, twin: true, link: e.stem().to_string(), join: None, note: None, links: Vec::new() },
                None => {
                    let id = src.as_ref().and_then(|s| s.id).filter(|id| !shared.used.contains(id) && !snap.nodes.contains_key(id)).unwrap_or_else(|| born(&tree.path(i)));
                    shared.used.insert(id);
                    let link = store.claim_stem(id, e.stem()).map_err(|err| err.to_string())?;
                    Card { id, twin: false, link, join: None, note: src, links: found }
                }
            };
            cards[i] = Some(card);
            units.push(Unit::File(i));
        }
        let topics = topics(&tree, &mut cards, snap, store)?;
        Ok(Pipeline { tree, status, cards, chats, topics, units, copied: HashMap::new(), preread })
    }

    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// 这个单元要交的几步命令（batch 的 `commands`）；空 = 不用做（已在库里、也已经连在主题卡里）。
    /// 卡要连进的主题卡还没交出就先建它（上级的主题卡更先），再连成员。
    pub fn steps(&mut self, unit: Unit, store: &dyn Store) -> Vec<Value> {
        let unit = match unit {
            Unit::File(i) => i,
            Unit::Chat(k) => return self.chat(k, store),
        };
        let card = self.cards[unit].as_ref().expect("单元都有卡");
        let (id, twin, join) = (card.id, card.twin, card.join);
        let mut steps = if twin { Vec::new() } else { self.entry(unit, store) };
        if let Some(t) = join.filter(|_| twin || !steps.is_empty()) {
            self.open(t, &mut steps);
            steps.push(connect(self.topics[t].id, id));
        }
        steps
    }

    /// 主题卡交出：库里没有就建，上级也同样先交、再把它连进上级。
    fn open(&mut self, t: usize, steps: &mut Vec<Value>) {
        if std::mem::replace(&mut self.topics[t].open, true) {
            return;
        }
        let topic = &self.topics[t];
        if !topic.reused {
            steps.push(json!({ "name": "create", "args": { "id": topic.id.to_string(), "title": topic.title, "kind": TOPIC, "status": Status::Draft } }));
        }
        if let Some(p) = topic.parent {
            let child = topic.id;
            self.open(p, steps);
            steps.push(connect(self.topics[p].id, child));
        }
    }

    /// 一段对话的 `create` 步：草稿，正文后面一行链到放进 files/ 的原导出文件（放不进就不链）。
    fn chat(&mut self, k: usize, store: &dyn Store) -> Vec<Value> {
        let c = &self.chats[k];
        if c.twin {
            return Vec::new();
        }
        let (id, title, entry) = (c.id.to_string(), c.title.clone(), c.entry);
        let original = copy(&self.tree, self.preread.as_deref(), &mut self.copied, store, entry).map_or(String::new(), |f| format!("[{f}](<../{}/{f}>)
", media::FILES_DIR));
        let body = format!("{}{original}", self.chats[k].body);
        vec![json!({ "name": "create", "args": { "id": id, "title": title, "body": body, "status": Status::Draft } })]
    }

    /// 一张还不在库里的卡：它的 `create` 步。
    fn entry(&mut self, i: usize, store: &dyn Store) -> Vec<Value> {
        let card = self.cards[i].as_ref().expect("单元都有卡");
        let (id, status) = (card.id.to_string(), self.status);
        let e = &self.tree.entries[i];
        let title = e.stem().to_string();
        let step = match e.kind {
            Kind::Json => unreachable!("对话导出走 Unit::Chat"),
            Kind::Markdown | Kind::Text => {
                let card = self.cards[i].as_ref().expect("单元都有卡");
                let src = card.note.as_ref().expect("笔记读过");
                let (tree, cards, copied, pre) = (&self.tree, &self.cards, &mut self.copied, self.preread.as_deref());
                let body = links::rewrite(tree, &src.body, &card.links, |t| cards[t].as_ref().map(|c| c.link.clone()), |t| copy(tree, pre, copied, store, t));
                json!({ "name": "create", "args": { "id": id, "title": title, "body": body, "status": status, "aliases": src.aliases, "props": src.props } })
            }
            // 照片 / 录音 / 视频卡：标题是 files/ 里的文件名（去掉扩展名），正文一行指向它，同 `attach` 建出来的一样。
            Kind::Media(m) => match copy(&self.tree, self.preread.as_deref(), &mut self.copied, store, i) {
                Some(f) => json!({ "name": "create", "args": { "id": id, "title": f.rsplit_once('.').map_or(f.as_str(), |(s, _)| s), "body": media::line(&f, "") + "\n", "kind": m.kind(), "status": status } }),
                None => return Vec::new(),
            },
            Kind::Pdf => match copy(&self.tree, self.preread.as_deref(), &mut self.copied, store, i) {
                // PDF 卡的正文是一行指向 files/ 的链接，文字是书名（这里是文件名；元数据里的书名要 PDFium，归 kb-reader）。
                Some(f) => json!({ "name": "create", "args": { "id": id, "title": title, "body": format!("[{}](<../{}/{f}>)\n", title.replace(['[', ']'], " ").trim(), media::FILES_DIR), "status": status } }),
                None => return Vec::new(),
            },
        };
        vec![step]
    }
}

fn connect(from: Id, to: Id) -> Value {
    json!({ "name": "connect", "args": { "from": from.to_string(), "to": to.to_string(), "type": "child" } })
}

/// 文件夹 → 主题卡（design/inbox.md 5.4）：标题是文件夹名，成员是里面的卡和子文件夹的主题卡，草稿（整理之后可以改，都要用户确认）。
/// 来源根本身不建（它就是被导入的那个库），根下的 notes/、files/ 也不建。库里已有同名主题卡就认它，只补成员，所以同一个库导两次不会多出主题卡。
/// 顺手把每张卡该连进哪张主题卡写进 `Card::join`（已经是成员的不连）。
fn topics(tree: &Tree, cards: &mut [Option<Card>], snap: &Snapshot, store: &dyn Store) -> Result<Vec<Topic>, String> {
    let mut folders = tree.folders();
    // 来源根下的 notes/、files/ 是知识库（和导出，design/export.md）的布局，不是分类：导回导出的文件夹不多出"notes"主题卡。
    folders.retain(|f| f != kb_domain::note::NOTES_DIR && f != media::FILES_DIR);
    let at: HashMap<&str, usize> = folders.iter().enumerate().map(|(k, f)| (f.as_str(), k)).collect();
    let mut out: Vec<Topic> = Vec::new();
    let mut members: Vec<HashSet<Id>> = Vec::new();
    for f in &folders {
        let title = f.rsplit('/').next().unwrap_or(f).to_string();
        let have = snap.nodes.values().find(|n| n.kind == TOPIC && n.title == title && !n.status.retired()).map(|n| n.id);
        members.push(have.map(|h| snap.members(h).collect()).unwrap_or_default());
        let id = match have {
            Some(h) => h,
            None => {
                let id = born(&tree.root.join(f));
                store.claim_stem(id, &title).map_err(|e| e.to_string())?;
                id
            }
        };
        out.push(Topic { title, id, reused: have.is_some(), parent: None, open: false });
    }
    for (k, f) in folders.iter().enumerate() {
        out[k].parent = f.rsplit_once('/').and_then(|(p, _)| at.get(p)).copied().filter(|&p| !members[p].contains(&out[k].id));
    }
    for (i, e) in tree.entries.iter().enumerate() {
        if let (Some(c), Some(&k)) = (cards[i].as_mut(), at.get(e.folder())) {
            c.join = Some(k).filter(|&k| !members[k].contains(&c.id));
        }
    }
    Ok(out)
}

/// 没有 ULID 的文件按它的创建时间和修改时间里早的那个生成 id（design/inbox.md 5.3），"时间"视图里旧笔记排在它当初写的日子。
fn born(path: &Path) -> Id {
    let m = fs::metadata(path).ok();
    let t = m.and_then(|m| [m.created().ok(), m.modified().ok()].into_iter().flatten().min()).unwrap_or_else(SystemTime::now);
    Id(ulid::Ulid::from_datetime(t).0)
}

/// 附件放进 files/（`Store::import_file`，全程序唯一的入口；同名同内容复用），每个只放一次。放不进的链接原样留着。
/// `pre`：这个文件已经读进内存的字节（只有来源是单个文件时才有），有就直接给存储，不再读一遍。
fn copy(tree: &Tree, pre: Option<&[u8]>, copied: &mut HashMap<usize, Option<String>>, store: &dyn Store, i: usize) -> Option<String> {
    copied
        .entry(i)
        .or_insert_with(|| {
            let path = tree.path(i);
            let file = match pre {
                Some(data) => Import::Bytes { name: tree.entries[i].name(), data },
                None => Import::Path(&path),
            };
            store.import_file(file).map_err(|e| eprintln!("导入附件 {} 失败：{e}", tree.entries[i].rel)).ok()
        })
        .clone()
}
