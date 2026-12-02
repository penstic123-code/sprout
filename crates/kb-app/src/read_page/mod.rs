//! 阅读（design/reading.md 第 2、4 节，ui-redesign.md「阅读规矩」）：导航的"阅读"打开书架（shelf.rs），悬停转成封面朝前、
//! 双击打开阅读页（book.rs）。书架盖在白板露出来的那块上（和收集盒同一格）；阅读页沉浸（同编辑页外壳：导航退下、聊天收起，
//! 左下角的圆钮照样叫出聊天），默认一半——书在左，右边就是活的白板（白板页面把镜头对到这本书的读书白板）；一个钮切铺满。
//! 读书白板 = 名字是书名的区域，"摘"把摘录放进它的空位（命令 `excerpt` 的 board），它全是草稿时就在收集盒里（inbox.md 第 1 节）。
//! 文档线程只有一条（books.rs 起）：这里拿一个客户端打开书（页尺寸）、取看得见的页的文字层；书页位图走位图缓存的 `page:` 来源。
//! 回信不叫醒窗口：有活没回来时 `frame` 返回 true，白板页面接着画。

mod book;
mod cache;
mod data;
mod pick;
mod shelf;
mod side_switch;

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{Arc, mpsc::Receiver},
};

use kb_domain::{Id, Snapshot};
use kb_reader::{Client, Job, OutlineItem, Reply, TextLayer, Tier, Want};
use kb_ui::{Event, Layer, Ui};

use crate::{notice::Tail, books::Paths, layers::{COVER, PAGE}, ops::Request, overlays::{Effect, Overlay, PageIn}};

pub use book::{BoardTarget, Reading};
#[cfg(feature = "shots")] // 只有截图要的再导出
pub use book::{column, pages, to_screen};
pub use data::Book;
#[cfg(feature = "shots")] // 只有截图要的再导出
pub use shelf::{dims, layout};
pub use side_switch::{CLICK as SIDE_SWITCH, In as SideSwitch};

/// 一本打开过的书：页尺寸（点）、目录书签树、取回来的文字层、交出去还没回来的文字层。
#[derive(Default)]
struct Doc {
    sizes: Option<Vec<[f32; 2]>>,
    outline: Vec<OutlineItem>,
    layers: HashMap<u32, TextLayer>,
    asked: HashSet<u32>,
    /// 每页文字层最近一次被用到的序号（LRU：满了丢最久没用的）。
    stamp: HashMap<u32, u64>,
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
    /// `reading` 表里最近读过的书（最近读的在前），书架按它排。
    recent_reads: Vec<Id>,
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
    /// 「选中即摘」摘的那一次摘录的标签：它的回信说「已摘」带撤销，别的摘录说「已加入」。
    pick_tag: pick::PickTag,
    /// 书和摘录标记按快照版本缓存（不每帧重扫）。
    cache: cache::Cache,
    /// 「选中即摘」开关（设置里记着，开书时交给阅读页；点顶栏钮时这里跟着变）。
    pub pick: bool,
    /// 最近摘下的那张卡：状态条的"跳过去"再把镜头带到它。
    added: Option<Id>,
    /// 等文档线程裁完高清 PNG 的框选摘录任务（token → CropJob）。
    pending_crops: HashMap<u64, book::CropJob>,
    next_token: u64,
    /// 帧序号（文字层 LRU 的"最近"）和上一帧开着的那本（换书时清别的书的文字层）。
    tick: u64,
    shown: Option<Id>,
    search_token: u64,
}

impl ReadPage {
    /// (客户端, 回信, 路径表) 是 `Books::reading` 给的。
    pub fn new((client, replies, paths): (Client, Receiver<Reply>, Paths)) -> Self {
        Self {
            open: false,
            client,
            replies,
            paths,
            docs: HashMap::new(),
            shelf: shelf::Shelf::default(),
            recent_reads: Vec::new(),
            reading: None,
            out: Vec::new(),
            effects: Vec::new(),
            board: None,
            placed: None,
            open_after: false,
            pick_tag: pick::PickTag::default(),
            cache: cache::Cache::default(),
            pick: false,
            added: None,
            pending_crops: HashMap::new(),
            next_token: 1,
            tick: 0,
            shown: None,
            search_token: 0,
        }
    }

    /// 导航的"阅读"：回到书架。
    pub fn show(&mut self) {
        self.open = true;
        self.reading = None;
        self.out.push(Request::Reading(None));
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

    /// 当前阅读中的书 id、书名与白板目标（供右侧白板切换器显示与查找读书白板框）。
    pub fn reading_book(&self) -> Option<(Id, &str, BoardTarget)> {
        let r = self.reading.as_ref().filter(|_| self.open)?;
        Some((r.book.id, &r.book.title, r.target.clone()))
    }

    /// 当前阅读区分屏宽度占比（0.26..=1.0）。
    pub fn split_ratio(&self, default: f32) -> f32 {
        self.reading.as_ref().map_or(default, |r| r.split_ratio(default))
    }

    /// 更新当前阅读页的摘录目标白板。
    pub fn set_board_target(&mut self, target: BoardTarget) {
        if let Some(r) = self.reading.as_mut() {
            r.target = target;
        }
    }

    /// 打开这本书的阅读页（书架的钮、收集盒里点读书白板）；镜头对到它的读书白板。
    pub fn open_book(&mut self, snap: &Snapshot, book: Id) {
        let Some(b) = self.cache.books(snap, &self.recent_reads).iter().find(|b| b.id == book).cloned() else { return };
        self.open = true;
        self.board = kb_domain::board::book_frame(snap, book)
            .and_then(|fid| snap.instances.iter().find(|i| i.parent == Some(fid)).map(|i| i.node))
            .or_else(|| snap.region_named(&b.title).and_then(|r| snap.instances.iter().find(|i| i.region == r.id)).map(|i| i.node));
        let mut reading = Reading::new(b);
        reading.pick = self.pick;
        self.reading = Some(reading);
        self.out.push(Request::Reading(None));
    }

    /// 回跳（reading.md 第 4 节）：打开一张摘录卡 = 书滚到原文、那一笔重写一遍；这本书没开着就先打开它。不是摘录返回 false（照常打开）。
    pub fn goto(&mut self, snap: &Snapshot, node: Id) -> bool {
        let Some((book, page, rects)) = data::source(snap, node) else { return false };
        if !self.reading.as_ref().is_some_and(|r| self.open && r.book.id == book) {
            self.open_book(snap, book);
        }
        let Some(r) = self.reading.as_mut().filter(|r| r.book.id == book) else { return false };
        r.goto(node, page, rects);
        true
    }

    /// 刚摘的卡已经在这份快照里有位置：交给白板页面对过去（白板画的那份快照可能晚一帧，白板页面找不到就下帧再找）。
    pub fn take_placed(&mut self, snap: &Snapshot) -> Option<Id> {
        let node = self.placed?;
        kb_domain::board::placed(snap, node).next().is_some().then(|| self.placed.take()).flatten()
    }

    /// 提交一笔框选截图任务给文档线程裁出高清 PNG。
    fn submit_crop(&mut self, book: Id, job: book::CropJob) {
        let Some(path) = self.paths.lock().expect("paths").get(&book.to_string()).cloned() else { return };
        let token = self.next_token;
        self.next_token += 1;
        let (page, rect) = (job.page, job.rect);
        self.pending_crops.insert(token, job);
        self.client.crop(token, path, page, rect, 1200);
    }

    /// 提交一次书内搜索给文档线程。
    fn submit_search(&mut self, book: Id, query: String) {
        let Some(path) = self.paths.lock().expect("paths").get(&book.to_string()).cloned() else { return };
        let token = self.next_token;
        self.next_token += 1;
        self.search_token = token;
        self.client.search(token, path, query);
    }

    /// 收文档线程的回信：页尺寸 + 目录、文字层、框选截图 PNG、书内搜索结果。
    fn poll(&mut self, text_cap: usize) {
        let by_path = |paths: &Paths, book: &kb_reader::Book| paths.lock().expect("paths").iter().find(|(_, p)| *p == book).and_then(|(id, _)| id.parse::<Id>().ok());
        while let Ok(reply) = self.replies.try_recv() {
            match reply {
                Reply::Opened { book, sizes, outline } => {
                    let Some(id) = by_path(&self.paths, &book) else { continue };
                    let sizes = sizes.inspect_err(|e| eprintln!("书打不开：{e}")).unwrap_or_default();
                    let doc = self.docs.entry(id).or_default();
                    doc.sizes = Some(sizes);
                    doc.outline = outline;
                }
                Reply::Text { want, layer } => {
                    let Some(id) = by_path(&self.paths, &want.book) else { continue };
                    let doc = self.docs.entry(id).or_default();
                    doc.asked.remove(&want.page);
                    doc.layers.insert(want.page, layer.inspect_err(|e| eprintln!("文字层取不到：{e}")).unwrap_or_default());
                    doc.stamp.insert(want.page, self.tick);
                    while doc.layers.len() > text_cap.max(1) {
                        let Some(old) = doc.stamp.iter().filter(|(p, _)| doc.layers.contains_key(p)).min_by_key(|(_, t)| **t).map(|(p, _)| *p) else { break };
                        doc.layers.remove(&old);
                        doc.stamp.remove(&old);
                    }
                }
                Reply::Cropped { token, png } => {
                    let Some(job) = self.pending_crops.remove(&token) else { continue };
                    match png {
                        Ok(png) => {
                            self.open_after = job.open_note;
                            let name = format!("excerpt-p{}-{token}.png", job.page + 1);
                            self.out.push(Request::ExcerptImage { name, png, args: job.args });
                        }
                        Err(e) => self.effects.push(Effect::Say(format!("框选截图失败：{e}"), Tail::Plain)),
                    }
                }
                Reply::Searched { token, query, hits } => {
                    if token == self.search_token
                        && let Ok(hits) = hits
                        && let Some(r) = self.reading.as_mut()
                    {
                        r.set_search_hits(query, hits);
                    }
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
        let tick = self.tick;
        if self.shown != Some(book) {
            // 换了书：别的书的文字层不再留（翻回去再取）。
            self.shown = Some(book);
            for (id, d) in &mut self.docs {
                if *id != book {
                    d.layers.clear();
                    d.stamp.clear();
                    d.asked.clear();
                }
            }
        }
        let Some(doc) = self.docs.get_mut(&book) else { return };
        for p in pages {
            doc.stamp.insert(*p, tick);
        }
        let missing: Vec<u32> = pages.iter().copied().filter(|p| !doc.layers.contains_key(p)).collect();
        if missing.iter().all(|p| doc.asked.contains(p)) {
            return;
        }
        let Some(path) = self.paths.lock().expect("paths").get(&book.to_string()).cloned() else { return };
        doc.asked = missing.iter().copied().collect();
        self.client.want(missing.into_iter().map(|page| Want { book: path.clone(), page, job: Job::Text, tier: Tier::TextLayer }).collect());
    }

}

impl ReadPage {
    /// 文档线程还有活没回来。窗口里不用它轮询（回信会经 wake 叫醒重画），离屏截图靠它等到回信再拍。
    #[cfg(feature = "shots")]
    pub fn pending(&self) -> bool {
        self.docs.values().any(|d| d.sizes.is_none() || !d.asked.is_empty()) || !self.pending_crops.is_empty()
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
        self.poll(f.theme.ui.read.text_cap as usize);
        self.tick += 1;
        let books = self.cache.books(f.snap, &self.recent_reads);
        self.ensure(f.root, &books);
        let pages = |docs: &HashMap<Id, Doc>, id: Id| docs.get(&id).and_then(|d| d.sizes.as_ref()).map_or(0, Vec::len);
        let busy = match self.reading.as_mut() {
            None => {
                let counts: Vec<usize> = books.iter().map(|b| pages(&self.docs, b.id)).collect();
                self.shelf.frame(ui, f, &books, &counts)
            }
            Some(r) => {
                let empty = HashMap::new();
                let (sizes, layers, outline) = self.docs.get(&r.book.id).map_or((&[][..], &empty, &[][..]), |d| (d.sizes.as_deref().unwrap_or(&[]), &d.layers, d.outline.as_slice()));
                let marks = self.cache.marks(f.snap, r.book.id);
                let drawn = r.frame(ui, f, sizes, layers, &marks, outline);
                for req in drawn.requests {
                    match req {
                        // 选中即摘发出的那一条摘录带标签，回信才认得它。
                        Request::Act("excerpt", args) if drawn.picked => {
                            let tag = self.next_token;
                            self.next_token += 1;
                            self.pick_tag.set(tag);
                            self.out.push(Request::ActTagged("excerpt", args, tag));
                        }
                        req => self.out.push(req),
                    }
                }
                let id = r.book.id;
                let busy = drawn.busy;
                let visible = drawn.visible;
                let crop = drawn.crop;
                let sq = drawn.search_query;
                self.want_text(id, &visible);
                if let Some(job) = crop {
                    self.submit_crop(id, job);
                }
                if let Some(q) = sq {
                    self.submit_search(id, q);
                }
                busy
            }
        };
        busy
    }

    /// kb-ui 的事件（摆完之后才有）：书架封面下的钮打开那本，阅读页的返回回书架、"摘"/"注"发命令、换右侧白板。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        if crate::notice::Notice::jump_clicked(events) {
            self.placed = self.added;
        }
        match self.reading.as_mut() {
            Some(r) => {
                let bid = r.book.id;
                let outline = self.docs.get(&bid).map_or(&[][..], |d| d.outline.as_slice());
                let marks = self.cache.marks(f.snap, bid);
                let h = r.handle(events, f.snap, outline, &marks);
                if let Some((req, open_note)) = h.excerpt {
                    self.open_after = open_note;
                    self.out.push(req);
                }
                if let Some(on) = h.pick {
                    self.pick = on;
                    self.out.push(Request::ReadPick(on));
                }
                let crop_job = h.crop;
                if h.open_board {
                    let book_title = r.book.title.clone();
                    match &r.target {
                        book::BoardTarget::Book => {
                            let region = kb_domain::board::book_frame(f.snap, bid).or_else(|| f.snap.region_named(&book_title).map(|reg| reg.id));
                            self.effects.push(Effect::OpenBookBoard { title: book_title, region });
                        }
                        book::BoardTarget::Main => {
                            r.full = false;
                            if let Some(reg) = f.snap.region_named("main") {
                                self.effects.push(Effect::PanBoard(kb_domain::board::Space::Root(reg.id)));
                            }
                        }
                        book::BoardTarget::Board { id, name } => {
                            if kb_domain::demo::is_board(f.snap, *id) {
                                self.effects.push(Effect::OpenBookBoard { title: name.clone(), region: Some(*id) });
                            } else {
                                r.full = false;
                                if let Some((sp, _)) = kb_domain::board::space(f.snap, *id) {
                                    self.effects.push(Effect::PanBoard(sp));
                                }
                            }
                        }
                    }
                }
                if let Some(node) = h.focus_card {
                    self.board = Some(node);
                }
                if h.back {
                    self.reading = None;
                    self.out.push(Request::Reading(None));
                }
                if let Some(job) = crop_job {
                    self.submit_crop(bid, job);
                }
            }
            None => {
                if let Some(book) = self.shelf.handle(events, f.import) {
                    self.open_book(f.snap, book);
                }
                self.effects.append(&mut self.shelf.effects);
            }
        }
    }

    fn back(&mut self) -> bool {
        let Some(r) = self.reading.as_mut() else { return false };
        if !r.escape() {
            self.reading = None;
            self.out.push(Request::Reading(None));
        }
        true
    }

    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        if let Some(r) = self.reading.as_mut() {
            r.field(ctx, f, &mut self.out);
        }
    }

    fn undo(&self) -> bool {
        self.reading.is_some()
    }

    fn take(&mut self) -> Vec<Effect> {
        self.out.extend(self.shelf.take().map(Request::Import));
        let mut res: Vec<Effect> = self.out.drain(..).map(Effect::Send).collect();
        res.append(&mut self.effects);
        res
    }

    /// 命令线程的回答：书架更新最近读过的顺序；阅读页恢复上次页码；刚摘的卡记下，等它上了白板镜头对过去；点了"注"的立即打开批注。
    fn reply(&mut self, name: &str, v: &serde_json::Value, tag: u64) {
        if name == "readings" {
            self.cache.forget();
            self.recent_reads = v.as_array().into_iter().flatten().filter_map(|m| m["book"].as_str()?.parse().ok()).collect();
            if let Some(r) = self.reading.as_mut() {
                r.resume(crate::panel_rows::read_marks(v).iter().find(|(book, _)| *book == r.book.id).map(|m| m.1));
            }
        }
        // 成败都要认标签（失败的回信没有 id），免得标签留着，被后来的普通摘录借用。
        let picked = name == "excerpt" && self.pick_tag.take(tag);
        if name == "excerpt"
            && let Some(id) = v["id"].as_str().and_then(|s| s.parse().ok())
        {
            self.placed = Some(id);
            self.added = Some(id);
            if std::mem::take(&mut self.open_after) {
                self.effects.push(Effect::Open(id, crate::page_view::Origin::Inbox));
            } else {
                // 摘完安静说一声，右边的卡已经被镜头带到；走开了的话点"跳过去"再带一次。
                let (text, tail) = if picked { ("已摘", Tail::Undo) } else { ("已加入", Tail::Jump) };
                self.effects.push(Effect::Say(text.into(), tail));
            }
        }
    }
}
