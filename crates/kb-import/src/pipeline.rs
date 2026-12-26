//! 一个来源 → 一串"单元"，每个单元是一张卡（或一张文件夹的主题卡）要交的几步命令（design/inbox.md 5.3、5.4）。
//! 构造时只读：读笔记、解析链接、判重（twin.rs）、先定好每张卡的 id 和它在 notes/ 里的文件名；
//! 真正往 files/ 复制附件推迟到这个单元被拼进一批时（`steps`），取消了的就不复制（例外：库里有一张可能是同一篇时，
//! 要先复制才比得出附件是不是同一份）；复制只有这一条路（导入线程上的 `Store::import_file`），
//! 图片、音频、视频、PDF、EPUB 都是放好之后交 `create`，命令线程上不复制大文件。
//! 对话导出（`Kind::Json`，chat.rs 按内容认）一个文件出好几张卡：每段对话一个单元（`Unit::Chat`），一律是草稿（是要每日整理摘成卡的原始材料），
//! 原文件也放进 files/、正文末尾一行链到它（原始材料保留）。认不出的 `.json` 不出单元。
//! 文件夹的主题卡不是单独的单元：成员的单元里带着"必要时先建主题卡、再连成员"，所以一批里的成员总连着它们的主题卡，中途取消文件夹结构也是全的。
//! 每张新卡带来源记录（provenance.rs）；跳过的那张库里的卡还没有记录就补上，和同一批的别的改动一起撤销。
//! 一个文件读不了、附件放不进，只算它自己失败（`failures`），别的照常导。

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    time::SystemTime,
};

use kb_domain::{frontmatter, media, origin, Id, Import, Props, Snapshot, Status, Store};
use serde_json::{json, Value};

use crate::{
    run::Failure,
    chat,
    links::{self, Link},
    note,
    provenance::Provenance,
    tree::{Kind, Tree},
    twin::{self, TOPIC},
};

/// 几个来源共用的：这次新用掉的 id、库里已有的卡（判重用）。文件名不在这里算：由存储预定（`Store::claim_stem`）。
pub struct Shared {
    /// 这次预定给新卡的 id（库里已有的 id 看快照）。
    used: HashSet<Id>,
    existing: twin::Index,
    /// 这次已经排上补来源记录的卡（来源里两份认到同一张时只补一次）。
    tagged: HashSet<Id>,
    /// 库里每张卡在 notes/ 里的文件名；认到了重复的笔记才取。
    stems: Option<HashMap<Id, String>>,
}

impl Shared {
    pub fn new(snap: &Snapshot) -> Shared {
        Shared { used: HashSet::new(), existing: twin::Index::new(snap), tagged: HashSet::new(), stems: None }
    }

    /// 库里那张卡没有来源记录（连同名的属性都没有，别人手写的不覆盖）：补上的那一步。
    fn tag(&mut self, snap: &Snapshot, id: Id, from: &origin::Origin) -> Option<Value> {
        let has = snap.props.get(&id).is_some_and(|p| kb_domain::prop::get(p, origin::KEY).is_some());
        (!has && self.tagged.insert(id)).then(|| json!({ "name": "set_property", "args": { "node": id.to_string(), "key": origin::KEY, "value": from.text() } }))
    }
}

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

/// 一个单元的卡。
#[derive(Clone, Copy)]
pub struct Target {
    pub id: Id,
    /// 库里已有（重复导入）：不再建。
    pub twin: bool,
}

/// 一个文件的卡：先定好的 id、在本库里的双链目标；读出来的笔记。
struct Card {
    at: Target,
    link: String,
    /// 要连进哪张主题卡（所在文件夹的；已经是它的成员就没有）。
    join: Option<usize>,
    note: Option<note::Source>,
    links: Vec<Link>,
    /// 给库里已有那张补来源记录的一步。
    tag: Option<Value>,
}

/// 一个单元：一个文件的卡（`tree.entries` 的下标），或对话导出里的一段对话（`Pipeline::chats` 的下标）。
#[derive(Clone, Copy, Debug)]
pub enum Unit {
    File(usize),
    Chat(usize),
}

/// 一段对话的卡：先定好的 id、出自哪个导出文件（复制原文件、链回它）。
struct Chat {
    at: Target,
    entry: usize,
    title: String,
    body: String,
    started: Option<SystemTime>,
    tag: Option<Value>,
}

/// 附件放进 files/ 的活：每个只放一次。
struct Files<'a> {
    /// 来源只是一个文件时，调用方已经读进来的字节（投递口读过一遍算操作 id）：读文字、复制附件都用它，不再读第二遍。
    preread: Option<Vec<u8>>,
    store: &'a dyn Store,
    /// 放进 files/ 后的名字；放不进的是原因（一句话，界面点开失败项时给人看）。
    copied: HashMap<usize, Result<String, String>>,
}

impl Files<'_> {
    /// 附件放进 files/（`Store::import_file`，全程序唯一的入口；同名同内容复用）。放不进的链接原样留着。
    fn copy(&mut self, tree: &Tree, i: usize) -> Option<String> {
        let (store, preread) = (self.store, &self.preread);
        self.copied
            .entry(i)
            .or_insert_with(|| {
                let path = tree.path(i);
                let file = match preread {
                    Some(data) => Import::Bytes { name: tree.entries[i].name(), data },
                    None => Import::Path(&path),
                };
                store.import_file(file).map_err(|e| e.to_string())
            })
            .clone()
            .ok()
    }

    fn failures(&self, tree: &Tree) -> Vec<Failure> {
        self.copied.iter().filter_map(|(i, r)| r.as_ref().err().map(|why| Failure { path: tree.path(*i), why: why.clone() })).collect()
    }
}

pub struct Pipeline<'a> {
    tree: Tree,
    from: Provenance,
    status: Status,
    cards: Vec<Option<Card>>,
    chats: Vec<Chat>,
    topics: Vec<Topic>,
    units: Vec<Unit>,
    files: Files<'a>,
    /// 读不了的笔记和对话导出。
    unread: Vec<Failure>,
    /// 有认不出的 `.json`。
    unrecognized: bool,
}

/// PDF / EPUB 卡的正文是一行指向 files/ 的链接，文字是书名（这里是文件名；元数据里的书名归 kb-reader）。
fn book_body(title: &str, file: &str) -> String {
    format!("[{}](<../{}/{file}>)\n", title.replace(['[', ']'], " ").trim(), media::FILES_DIR)
}

/// 照片 / 录音 / 视频卡：标题是 files/ 里的文件名（去掉扩展名），正文一行指向它，同 `attach` 建出来的一样。
fn media_card(file: &str) -> (String, String) {
    (file.rsplit_once('.').map_or(file, |(s, _)| s).to_string(), media::line(file, "") + "\n")
}

impl<'a> Pipeline<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(tree: Tree, from: Provenance, status: Status, snap: &Snapshot, shared: &mut Shared, store: &'a dyn Store, preread: Option<Vec<u8>>) -> Result<Pipeline<'a>, String> {
        let preread = preread.filter(|_| tree.entries.len() == 1);
        let mut files = Files { preread, store, copied: HashMap::new() };
        let n = tree.entries.len();
        let (mut unread, mut unrecognized) = (Vec::new(), false);
        // 先读笔记、解析链接：被笔记引用的附件跟着笔记走，不单独成卡。
        let mut notes: Vec<Option<(note::Source, Vec<Link>)>> = (0..n).map(|_| None).collect();
        let mut linked = vec![false; n];
        let mut convs: Vec<Vec<chat::Conversation>> = (0..n).map(|_| Vec::new()).collect();
        for (i, e) in tree.entries.iter().enumerate() {
            if !matches!(e.kind, Kind::Markdown | Kind::Text | Kind::Json) {
                continue;
            }
            let text = match &files.preread {
                Some(data) => String::from_utf8(data.clone()).map_err(|err| err.to_string()),
                None => fs::read_to_string(tree.path(i)).map_err(|err| err.to_string()),
            };
            let text = match text {
                Ok(t) => t,
                Err(err) => {
                    unread.push(Failure { path: tree.path(i), why: err });
                    continue;
                }
            };
            if e.kind == Kind::Json {
                match chat::read(&text) {
                    Some(c) => convs[i] = c,
                    None => unrecognized = true,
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
                    // 对话只比说的话：库里那张末尾链着当时那份导出文件，每次导出的文件都不一样。
                    let twin = shared.existing.candidates(snap, &c.title, &body).first().copied();
                    let (at, tag) = match twin {
                        Some(id) => (Target { id, twin: true }, shared.tag(snap, id, &from.chat(&e.rel, c.at))),
                        None => {
                            let id = c.at.map_or_else(|| born(&tree.path(i)), |t| Id(ulid::Ulid::from_datetime(t).0));
                            shared.used.insert(id);
                            store.claim_stem(id, &c.title).map_err(|err| err.to_string())?;
                            (Target { id, twin: false }, None)
                        }
                    };
                    units.push(Unit::Chat(chats.len()));
                    chats.push(Chat { at, entry: i, title: c.title, body, started: c.at, tag });
                }
                continue;
            }
            // 读不了的笔记不出卡；被笔记引用的附件跟着笔记走。
            if linked[i] || (matches!(e.kind, Kind::Markdown | Kind::Text) && notes[i].is_none()) {
                continue;
            }
            let (src, found) = notes[i].take().map_or((None, Vec::new()), |(s, l)| (Some(s), l));
            let twin = find_twin(&tree, i, src.as_ref(), &found, snap, shared, &mut files);
            let card = match twin {
                Some(id) => {
                    let tag = shared.tag(snap, id, &from.file(&e.rel));
                    // 别的笔记指向它的双链写它在库里真实的文件名。
                    if shared.stems.is_none() {
                        shared.stems = Some(store.file_stems().map_err(|err| err.to_string())?);
                    }
                    let link = shared.stems.as_ref().and_then(|s| s.get(&id).cloned()).unwrap_or_else(|| e.stem().to_string());
                    Card { at: Target { id, twin: true }, link, join: None, note: None, links: Vec::new(), tag }
                }
                None => {
                    let id = src.as_ref().and_then(|s| s.id).filter(|id| !shared.used.contains(id) && !snap.nodes.contains_key(id)).unwrap_or_else(|| born(&tree.path(i)));
                    shared.used.insert(id);
                    let link = store.claim_stem(id, e.stem()).map_err(|err| err.to_string())?;
                    Card { at: Target { id, twin: false }, link, join: None, note: src, links: found, tag: None }
                }
            };
            cards[i] = Some(card);
            units.push(Unit::File(i));
        }
        let topics = topics(&tree, &mut cards, snap, store)?;
        Ok(Pipeline { tree, from, status, cards, chats, topics, units, files, unread, unrecognized })
    }

    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// 这个单元的卡。
    pub fn target(&self, unit: Unit) -> Target {
        match unit {
            Unit::File(i) => self.cards[i].as_ref().expect("单元都有卡").at,
            Unit::Chat(k) => self.chats[k].at,
        }
    }

    /// 到现在为止读不了、放不进的文件（哪个、为什么）。
    pub fn failures(&self) -> Vec<Failure> {
        self.unread.iter().cloned().chain(self.files.failures(&self.tree)).collect()
    }

    pub fn unrecognized(&self) -> bool {
        self.unrecognized
    }

    /// 对话的原导出文件放进 files/（同内容复用）。投递口删原件之前用：几段对话全是库里已有的，这一份导出也得留着。
    pub fn keep_exports(&mut self) {
        for k in 0..self.chats.len() {
            self.files.copy(&self.tree, self.chats[k].entry);
        }
    }

    /// 这个单元要交的几步命令（batch 的 `commands`）。新卡一步都没有 = 附件放不进，没建成；
    /// 库里已有的卡空着 = 什么都不用补。卡要连进的主题卡还没交出就先建它（上级的主题卡更先），再连成员。
    pub fn steps(&mut self, unit: Unit) -> Vec<Value> {
        let unit = match unit {
            Unit::File(i) => i,
            Unit::Chat(k) => return self.chat(k),
        };
        let card = self.cards[unit].as_ref().expect("单元都有卡");
        let (Target { id, twin }, join) = (card.at, card.join);
        let mut steps = if twin { card.tag.clone().into_iter().collect() } else { self.entry(unit) };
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
    fn chat(&mut self, k: usize) -> Vec<Value> {
        let c = &self.chats[k];
        if c.at.twin {
            return c.tag.clone().into_iter().collect();
        }
        let original = self.files.copy(&self.tree, c.entry).map_or(String::new(), |f| format!("[{f}](<../{}/{f}>)\n", media::FILES_DIR));
        let from = self.from.chat(&self.tree.entries[c.entry].rel, c.started);
        let body = format!("{}{original}", c.body);
        vec![json!({ "name": "create", "args": { "id": c.at.id.to_string(), "title": c.title, "body": body, "status": Status::Draft, "props": prop_line(&from) } })]
    }

    /// 一张还不在库里的卡：它的 `create` 步。
    fn entry(&mut self, i: usize) -> Vec<Value> {
        let (tree, cards, files) = (&self.tree, &self.cards, &mut self.files);
        let card = cards[i].as_ref().expect("单元都有卡");
        let (id, status) = (card.at.id.to_string(), self.status);
        let e = &tree.entries[i];
        let record = prop_line(&self.from.file(&e.rel));
        let title = e.stem().to_string();
        let step = match e.kind {
            Kind::Json => unreachable!("对话导出走 Unit::Chat"),
            Kind::Markdown | Kind::Text => {
                let src = card.note.as_ref().expect("笔记读过");
                let body = links::rewrite(tree, &src.body, &card.links, |t| cards[t].as_ref().map(|c| c.link.clone()), |t| files.copy(tree, t));
                json!({ "name": "create", "args": { "id": id, "title": title, "body": body, "status": status, "aliases": src.aliases, "props": format!("{}{record}", src.props) } })
            }
            Kind::Media(m) => match files.copy(tree, i) {
                Some(f) => {
                    let (title, body) = media_card(&f);
                    json!({ "name": "create", "args": { "id": id, "title": title, "body": body, "kind": m.kind(), "status": status, "props": record } })
                }
                None => return Vec::new(),
            },
            Kind::Pdf | Kind::Epub => match files.copy(tree, i) {
                Some(f) => json!({ "name": "create", "args": { "id": id, "title": title, "body": book_body(&title, &f), "kind": "source", "status": status, "props": record } }),
                None => return Vec::new(),
            },
        };
        vec![step]
    }
}

/// 来源记录在 `create` 的 `props` 里的那一行。
fn prop_line(from: &origin::Origin) -> String {
    format!("{}:{}\n", origin::KEY, from.raw())
}

/// 第 i 个文件在库里已经有同一份的那张卡（认法在 twin.rs）。
fn find_twin(tree: &Tree, i: usize, src: Option<&note::Source>, found: &[Link], snap: &Snapshot, shared: &Shared, files: &mut Files) -> Option<Id> {
    let e = &tree.entries[i];
    // 导回本软件导出的笔记时它带着的旧记录（note.rs 改了名），不拿来认同一篇。
    let skip = format!("ob_{}", origin::KEY);
    let pick = |have: Vec<Id>, body: &str, props: &Props, aliases: &[String]| have.into_iter().find(|&id| twin::same(snap, id, body, props, aliases, &skip));
    match e.kind {
        Kind::Markdown | Kind::Text => {
            let src = src?;
            let have = shared.existing.candidates(snap, e.stem(), &src.body);
            if have.is_empty() {
                return None;
            }
            let body = links::rewrite(tree, &src.body, found, |t| Some(tree.entries[t].stem().to_string()), |t| files.copy(tree, t));
            let props: Props = frontmatter::fields(&src.props).into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            pick(have, &body, &props, &src.aliases)
        }
        Kind::Media(_) | Kind::Pdf | Kind::Epub => {
            if !shared.existing.titled(e.stem()) {
                return None;
            }
            // 同名附件内容不同是两样东西：放进 files/ 拿到名字（同内容才会同名）再比。
            let file = files.copy(tree, i)?;
            let (title, body) = if matches!(e.kind, Kind::Pdf | Kind::Epub) { (e.stem().to_string(), book_body(e.stem(), &file)) } else { media_card(&file) };
            pick(shared.existing.candidates(snap, &title, &body), &body, &Props::new(), &[])
        }
        Kind::Json => None,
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
            c.join = Some(k).filter(|&k| !members[k].contains(&c.at.id));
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
