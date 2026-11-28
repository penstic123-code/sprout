//! 阅读（design/reading.md 第 2、4 节，ui-redesign.md「阅读规矩」）：导航的"阅读"打开书架（shelf.rs），点一本转成封面朝前，
//! 封面下的钮打开阅读页（book.rs）。书架盖在白板露出来的那块上（和收集盒同一格）；阅读页沉浸（同编辑页外壳：导航退下、聊天收起，
//! 左下角的圆钮照样叫出聊天），默认一半——书在左，右边就是活的白板（白板页面把镜头对到这本书的读书白板）；一个钮切铺满。
//! 读书白板 = 名字是书名的区域，"摘"把摘录放进它的空位（命令 `excerpt` 的 board），它全是草稿时就在收集盒里（inbox.md 第 1 节）。
//! 文档线程只有一条（books.rs 起）：这里拿一个客户端打开书（页尺寸）、取看得见的页的文字层；书页位图走位图缓存的 `page:` 来源。
//! 回信不叫醒窗口：有活没回来时 `frame` 返回 true，白板页面接着画。

mod book;
mod data;
mod shelf;

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Arc, mpsc::Receiver},
};

use kb_domain::{Id, Snapshot};
use kb_reader::{Client, Job, Reply, TextLayer, Tier, Want};
use kb_ui::{Event, Layer, Ui};

use crate::{books::Paths, layers::{COVER, PAGE}, ops::Request, overlays::{Effect, Overlay, PageIn}};

pub use book::{Reading, column, pages, to_screen};
pub use data::Book;
pub use shelf::{dims, layout};

/// 一本打开过的书：页尺寸（点）、取回来的文字层、交出去还没回来的文字层。
#[derive(Default)]
struct Doc {
    sizes: Option<Vec<[f32; 2]>>,
    layers: HashMap<u32, TextLayer>,
    asked: HashSet<u32>,
}

pub struct ReadPage {
    /// 书架或阅读页开着。
    pub open: bool,
    client: Client,
    replies: Receiver<Reply>,
    /// 书 id → 文件：位图来源按它找文件（books.rs）。
    paths: Paths,
    docs: HashMap<Id, Doc>,
    shelf: shelf::Shelf,
    /// 开着的那本（None = 书架）。
    reading: Option<Reading>,
    out: Vec<Request>,
    /// 交给外壳的副作用（例如切换右侧白板或打开刚批注的摘录卡）。
    effects: Vec<Effect>,
    /// 白板页面要把镜头对到的那张卡（读书白板的第一张、刚摘的那张）。
    pub board: Option<Id>,
    /// 刚摘的卡：等它出现在白板上再对过去；open = 批注时立即打开编辑。
    placed: Option<Id>,
    open_after: bool,
}

impl ReadPage {
    /// (客户端, 回信, 路径表) 是 `Books::reading` 给的。
    pub fn new((client, replies, paths): (Client, Receiver<Reply>, Paths)) -> Self {
        Self { open: false, client, replies, paths, docs: HashMap::new(), shelf: shelf::Shelf::default(), reading: None, out: Vec::new(), effects: Vec::new(), board: None, placed: None, open_after: false }
    }

    /// 导航的"阅读"：回到书架。
    pub fn show(&mut self) {
        self.open = true;
        self.reading = None;
    }

    /// 阅读页开着：沉浸（导航、白板的控件退下，聊天收起）。
    pub fn zen(&self) -> bool {
        self.open && self.reading.is_some()
    }

    /// 一半：书在左，右边是白板（白板页面按它把镜头往右挪）。
    pub fn half(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| !r.full)
    }

    /// 一半 / 铺满（顶栏的钮；离屏截图直接设）。
    pub fn set_full(&mut self, full: bool) {
        if let Some(r) = self.reading.as_mut() {
            r.full = full;
        }
    }

    /// 打开这本书的阅读页（书架的钮、收集盒里点读书白板）；镜头对到它的读书白板。
    pub fn open_book(&mut self, snap: &Snapshot, book: Id) {
        let Some(b) = data::books(snap).into_iter().find(|b| b.id == book) else { return };
        self.open = true;
        self.shelf.front = Some(book);
        self.board = snap.region_named(&b.title).and_then(|r| snap.instances.iter().find(|i| i.region == r.id)).map(|i| i.node);
        self.reading = Some(Reading::new(b));
    }

    /// 回跳（reading.md 第 4 节）：读着书时打开这本书的一张摘录卡 = 书滚到原文、那一笔重写一遍。不是这本书的摘录返回 false（照常打开）。
    pub fn goto(&mut self, snap: &Snapshot, node: Id) -> bool {
        let Some(r) = self.reading.as_mut().filter(|_| self.open) else { return false };
        match data::source(snap, node) {
            Some((book, page, rects)) if book == r.book.id => {
                r.goto(node, page, rects);
                true
            }
            _ => false,
        }
    }

    /// 刚摘的卡已经在这份快照里有位置：交给白板页面对过去（白板画的那份快照可能晚一帧，白板页面找不到就下帧再找）。
    pub fn take_placed(&mut self, snap: &Snapshot) -> Option<Id> {
        let node = self.placed?;
        snap.instances.iter().any(|i| i.node == node).then(|| self.placed.take()).flatten()
    }

    /// 收文档线程的回信：页尺寸、文字层。
    fn poll(&mut self) {
        let by_path = |paths: &Paths, book: &kb_reader::Book| paths.lock().expect("paths").iter().find(|(_, p)| *p == book).and_then(|(id, _)| id.parse::<Id>().ok());
        while let Ok(reply) = self.replies.try_recv() {
            match reply {
                Reply::Opened { book, sizes } => {
                    let Some(id) = by_path(&self.paths, &book) else { continue };
                    let sizes = sizes.inspect_err(|e| eprintln!("书打不开：{e}")).unwrap_or_default();
                    self.docs.entry(id).or_default().sizes = Some(sizes);
                }
                Reply::Text { want, layer } => {
                    let Some(id) = by_path(&self.paths, &want.book) else { continue };
                    let doc = self.docs.entry(id).or_default();
                    doc.asked.remove(&want.page);
                    doc.layers.insert(want.page, layer.inspect_err(|e| eprintln!("文字层取不到：{e}")).unwrap_or_default());
                }
                _ => {}
            }
        }
    }

    /// 登记书的文件、没打开过的交文档线程打开（只取页尺寸，很快）。没有知识库文件夹（假数据）时什么也不做。
    fn ensure(&mut self, root: Option<&Path>, books: &[Book]) {
        let Some(root) = root else { return };
        for b in books {
            if self.docs.contains_key(&b.id) {
                continue;
            }
            let path: kb_reader::Book = Arc::from(root.join(&b.file));
            self.paths.lock().expect("paths").insert(b.id.to_string(), path.clone());
            self.docs.insert(b.id, Doc::default());
            self.client.open(path);
        }
    }

    /// 交上看得见的页还缺的文字层（整份换掉上次交的）。
    fn want_text(&mut self, book: Id, pages: &[u32]) {
        let Some(doc) = self.docs.get_mut(&book) else { return };
        let missing: Vec<u32> = pages.iter().copied().filter(|p| !doc.layers.contains_key(p)).collect();
        if missing.iter().all(|p| doc.asked.contains(p)) {
            return;
        }
        let Some(path) = self.paths.lock().expect("paths").get(&book.to_string()).cloned() else { return };
        doc.asked = missing.iter().copied().collect();
        self.client.want(missing.into_iter().map(|page| Want { book: path.clone(), page, job: Job::Text, tier: Tier::TextLayer }).collect());
    }

}

impl Overlay for ReadPage {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        self.open = false;
        self.reading = None;
    }

    /// 书架在盖层那一格；读书时沉浸，在编辑页那一层（聊天叫出来时仍在它上面）。
    fn layer(&self) -> Layer {
        if self.zen() { PAGE } else { COVER }
    }

    /// 画这一帧（书架在收集盒那一格，阅读页在编辑页那一层）；返回还要不要接着画（过渡在走、文档线程还有活没回来）。
    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        self.poll();
        let books = data::books(f.snap);
        self.ensure(f.root, &books);
        let waiting = self.docs.values().any(|d| d.sizes.is_none() || !d.asked.is_empty());
        let pages = |docs: &HashMap<Id, Doc>, id: Id| docs.get(&id).and_then(|d| d.sizes.as_ref()).map_or(0, Vec::len);
        let busy = match self.reading.as_mut() {
            None => {
                let counts: Vec<usize> = books.iter().map(|b| pages(&self.docs, b.id)).collect();
                self.shelf.frame(ui, f, &books, &counts)
            }
            Some(r) => {
                let empty = HashMap::new();
                let (sizes, layers) = self.docs.get(&r.book.id).map_or((&[][..], &empty), |d| (d.sizes.as_deref().unwrap_or(&[]), &d.layers));
                let drawn = r.frame(ui, f, sizes, layers, &data::marks(f.snap, r.book.id));
                self.out.extend(drawn.requests);
                let id = r.book.id;
                self.want_text(id, &drawn.visible);
                drawn.busy
            }
        };
        busy || waiting
    }

    /// kb-ui 的事件（摆完之后才有）：书架封面下的钮打开那本，阅读页的返回回书架、"摘"/"注"发命令、换右侧白板。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        match self.reading.as_mut() {
            Some(r) => {
                let h = r.handle(events, f.snap);
                if let Some((req, open_note)) = h.excerpt {
                    self.open_after = open_note;
                    self.out.push(req);
                }
                if let Some(target) = h.board {
                    let book_title = r.book.title.clone();
                    match target {
                        book::BoardTarget::Book => {
                            if let Some(reg) = f.snap.region_named(&book_title) {
                                if let Some(node) = f.snap.instances.iter().find(|i| i.region == reg.id).map(|i| i.node) {
                                    self.board = Some(node);
                                } else {
                                    self.effects.push(Effect::PanBoard(kb_domain::board::Space::Root(reg.id)));
                                }
                            }
                        }
                        book::BoardTarget::Main => {
                            if let Some(reg) = f.snap.region_named("main") {
                                self.effects.push(Effect::PanBoard(kb_domain::board::Space::Root(reg.id)));
                            }
                        }
                        book::BoardTarget::Board { id, .. } => {
                            if let Some((sp, _)) = kb_domain::board::space(f.snap, id) {
                                self.effects.push(Effect::PanBoard(sp));
                            }
                        }
                    }
                }
                if h.back {
                    self.reading = None;
                }
            }
            None => {
                if let Some(book) = self.shelf.handle(events, f.import) {
                    self.open_book(f.snap, book);
                }
                if std::mem::take(&mut self.shelf.clear_import) {
                    self.effects.push(Effect::ClearImport);
                }
            }
        }
    }

    fn back(&mut self) {
        if let Some(r) = self.reading.as_mut()
            && !r.escape()
        {
            self.reading = None;
        }
    }

    fn undo(&self) -> bool {
        self.reading.is_some()
    }

    fn take(&mut self) -> Vec<Effect> {
        self.out.extend(self.shelf.take().map(Request::Import));
        self.out.append(&mut self.shelf.asks);
        let mut res: Vec<Effect> = self.out.drain(..).map(Effect::Send).collect();
        res.append(&mut self.effects);
        res
    }

    /// 命令线程的回答：刚摘的卡记下，等它上了白板镜头对过去；点了"注"的立即打开批注。
    fn reply(&mut self, name: &str, v: &serde_json::Value, _tag: u64) {
        if name == "excerpt"
            && let Some(id) = v["id"].as_str().and_then(|s| s.parse().ok())
        {
            self.placed = Some(id);
            if std::mem::take(&mut self.open_after) {
                self.effects.push(Effect::Open(id, crate::page_view::Origin::Inbox));
            }
        }
    }
}
