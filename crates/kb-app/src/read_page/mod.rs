//! 阅读（design/reading.md 第 2、4 节，ui-redesign.md「阅读规矩」）：导航的"阅读"打开书架（shelf.rs），悬停转成封面朝前、
//! 双击打开阅读页（book.rs）。书架盖在白板露出来的那块上（和收集盒同一格）；阅读页沉浸（同编辑页外壳：导航退下、聊天收起，
//! 左下角的圆钮照样叫出聊天），默认一半——书在左，右边就是活的白板（白板页面把镜头对到这本书的读书白板）；一个钮切铺满。
//! 读书白板 = 名字是书名的区域，"摘"把摘录放进它的空位（命令 `excerpt` 的 board），它全是草稿时就在收集盒里（inbox.md 第 1 节）。
//! 文档线程只有一条（books.rs 起）：这里拿一个客户端打开书（页尺寸）、取看得见的页的文字层；书页位图走位图缓存的 `page:` 来源。
//! 回信不叫醒窗口：有活没回来时 `frame` 返回 true，白板页面接着画。

mod book;
mod cache;
mod data;
mod drop;
mod epub_lay;
mod pick;
mod shelf;
mod shelf_menu;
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
#[cfg(test)]
pub use data::BookStatus;
pub use side_switch::{CLICK as SIDE_SWITCH, In as SideSwitch};

/// 一本打开过的书：页尺寸（点）、目录书签树、取回来的文字层、交出去还没回来的文字层，以及 EPUB 原生排版结果。
#[derive(Default)]
struct Doc {
    sizes: Option<Vec<[f32; 2]>>,
    outline: Vec<OutlineItem>,
    layers: HashMap<u32, TextLayer>,
    asked: HashSet<u32>,
    /// 每页文字层最近一次被用到的序号（LRU：满了丢最久没用的）。
    stamp: HashMap<u32, u64>,
    epub: Option<Arc<kb_reader::EpubBook>>,
    epub_lay: Option<Arc<epub_lay::EpubLayout>>,
    epub_key: Option<u64>,
    has_cover: bool,
}

pub struct ReadPage {
    /// 书架或阅读页开着。
    pub open: bool,
    pub(crate) from_study: bool,
    client: Client,
    replies: Receiver<Reply>,
    /// 书 id → 文件：位图来源按它找文件（books.rs）。
    paths: Paths,
    docs: HashMap<Id, Doc>,
    shelf: shelf::Shelf,
    /// `reading` 表里最近读过的书（最近读的在前），书架按它排。
    recent_reads: Vec<Id>,
    /// `reading` 表里每本书最近一次读到的页码（1 起始），供书架封面底线展示阅读进度。
    read_positions: HashMap<Id, u32>,
    /// 开着的那本（None = 书架）。
    reading: Option<Reading>,
    out: Vec<Request>,
    /// 交给外壳的副作用（例如切换右侧白板或打开刚批注的摘录卡）。
    effects: Vec<Effect>,
    /// 白板页面要把镜头对到的那张卡（读书白板的第一张、刚摘的那张）。
    pub board: Option<Id>,
    /// 刚摘的卡：等它出现在白板上再对过去；open = 批注时立即打开编辑。
    placed: Option<Id>,
    open_after: Option<u64>,
    /// 「选中即摘」摘的那一次摘录的标签：它的回信说「已摘」带撤销，别的摘录说「已加入」。
    pick_tag: pick::PickTag,
    /// 「制卡」动作条发出的摘录标签：回信说「已制成闪卡」带撤销。
    card_tags: HashSet<u64>,
    /// 手动放置和拖动制卡不抢镜头。
    fixed_tags: HashSet<u64>,
    /// 等待 EPUB 分页完成后立即回跳的目标摘录卡。
    pending_goto: Option<Id>,
    /// 书和摘录标记按快照版本缓存（不每帧重扫）。
    cache: cache::Cache,
    /// 「选中即摘」开关（设置里记着，开书时交给阅读页；点顶栏钮时这里跟着变）。
    pub pick: bool,
    /// EPUB 字号步进档（`-3..=5`），会话内跨书保持同步。
    pub epub_step: i8,
    /// 调整 EPUB 字号后需要重新定位的段落 CFI。
    reanchor_cfi: Option<String>,
    /// 等文档线程裁完高清 PNG 的框选摘录任务（token → CropJob）。
    pending_crops: HashMap<u64, book::CropJob>,
    next_token: u64,
    /// 帧序号（文字层 LRU 的"最近"）和上一帧开着的那本（换书时清别的书的文字层）。
    tick: u64,
    shown: Option<Id>,
    search_token: u64,
    /// 默认主白板区域名（`[space] default_board`），在帧/事件里随设置同步。
    main_board: String,
    /// 退出阅读页 / 退回书架时，若当前白板停在临时打开的读书白板单张上，需要关掉回到原地图。
    close_sheet: bool,
}

fn main_space(snap: &Snapshot, main_board: &str) -> Option<kb_domain::board::Space> {
    snap.region_named(main_board)
        .filter(|reg| reg.page.is_none() && reg.id != kb_domain::shelf::ID)
        .map(|reg| kb_domain::board::Space::Root(reg.id))
}

/// 右侧分屏和摘录使用相同的读书白板，还没有时先显示主白板。
pub(crate) fn book_space(snap: &Snapshot, main_board: &str, book_id: Id, book_title: &str) -> Option<kb_domain::board::Space> {
    kb_domain::board::reading_space(snap, book_id, book_title)
        .or_else(|| main_space(snap, main_board))
}

fn target_space(snap: &Snapshot, main_board: &str, book_id: Id, book_title: &str, target: &BoardTarget) -> Option<kb_domain::board::Space> {
    match target {
        BoardTarget::Book => book_space(snap, main_board, book_id, book_title),
        BoardTarget::Main => main_space(snap, main_board),
        BoardTarget::Board { id, .. } => kb_domain::board::space(snap, *id).map(|(sp, _)| sp),
    }
}

/// 记录 EPUB 字号步进变化，并在首次变化时记下当前段落 CFI 供重排后回锚。
fn record_font_step(epub_step: &mut i8, reanchor_cfi: &mut Option<String>, doc: Option<&Doc>, r: &Reading, step: i8) {
    *epub_step = step;
    if reanchor_cfi.is_none() {
        *reanchor_cfi = r.current_cfi.clone().or_else(|| {
            doc.and_then(|d| d.epub_lay.as_ref())
                .and_then(|l| l.page_cfi(r.active_page_idx()))
                .map(str::to_string)
        });
    }
}

impl ReadPage {
    /// (客户端, 回信, 路径表) 是 `Books::reading` 给的。
    pub fn new((client, replies, paths): (Client, Receiver<Reply>, Paths)) -> Self {
        Self {
            open: false,
            from_study: false,
            client,
            replies,
            paths,
            docs: HashMap::new(),
            shelf: shelf::Shelf::default(),
            recent_reads: Vec::new(),
            read_positions: HashMap::new(),
            reading: None,
            out: Vec::new(),
            effects: Vec::new(),
            board: None,
            placed: None,
            open_after: None,
            pick_tag: pick::PickTag::default(),
            card_tags: HashSet::new(),
            fixed_tags: HashSet::new(),
            pending_goto: None,
            cache: cache::Cache::default(),
            pick: false,
            epub_step: 0,
            reanchor_cfi: None,
            pending_crops: HashMap::new(),
            next_token: 1,
            tick: 0,
            shown: None,
            search_token: 0,
            main_board: "main".into(),
            close_sheet: false,
        }
    }

    /// 导航的"阅读"：回到书架。
    pub fn show(&mut self) {
        self.open = true;
        if self.reading.take().is_some() {
            self.close_sheet = true;
        }
        self.shelf.blur();
        self.board = None;
        self.placed = None;
        self.pending_goto = None;
        self.reanchor_cfi = None;
        self.out.push(Request::Reading(None));
    }

    /// 阅读页开着：沉浸（导航、白板的控件退下，聊天收起）。
    pub fn zen(&self) -> bool {
        self.open && self.reading.is_some()
    }

    pub(crate) fn hide_header(&mut self, hide: bool) {
        if let Some(r) = self.reading.as_mut() { r.hide_header = hide; }
    }

    /// 一半：书在左，右边是白板（白板页面按它把镜头往右挪）。
    pub fn half(&self) -> bool {
        self.reading.as_ref().is_some_and(|r| !r.full)
    }

    /// 一半 / 铺满（顶栏的钮；离屏截图直接设）。
    pub fn set_full(&mut self, full: bool) {
        if let Some(r) = self.reading.as_mut() {
            r.set_full(full);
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

    /// 打开这本书的阅读页（书架的钮、收集盒里点读书白板）；默认左右分屏，右侧白板对到它的读书白板。
    pub fn open_book(&mut self, snap: &Snapshot, book: Id) {
        let Some(b) = self.cache.books(snap, &self.recent_reads).iter().find(|b| b.id == book).cloned() else { return };
        self.open = true;
        self.board = None;
        self.placed = None;
        self.pending_goto = None;
        self.reanchor_cfi = None;
        if let Some(sp) = book_space(snap, &self.main_board, book, &b.title) {
            self.close_sheet = false;
            self.effects.push(Effect::PanBoard(sp));
        } else {
            self.close_sheet = true;
        }
        let mut reading = Reading::new(b);
        reading.pick = self.pick;
        reading.font_step = self.epub_step;
        if !self.main_board.is_empty() {
            reading.main_board.clone_from(&self.main_board);
        }
        self.reading = Some(reading);
        self.out.push(Request::Reading(None));
    }

    /// 查原文不移动背后的白板，也不改变复习队列。
    pub(crate) fn study_source(&mut self, snap: &Snapshot, node: Id) -> bool {
        let start = self.effects.len();
        if !self.goto(snap, node) { return false; }
        self.effects.truncate(start);
        self.set_full(true);
        self.from_study = true;
        true
    }

    /// 回跳（reading.md 第 4 节）：打开一张摘录卡 = 书滚到原文、那一笔重写一遍；这本书没开着就先打开它。不是摘录返回 false（照常打开）。
    pub fn goto(&mut self, snap: &Snapshot, node: Id) -> bool {
        let hit = data::source_with(snap, node, |b| self.docs.get(&b).and_then(|d| d.epub_lay.as_deref()));
        match hit {
            Some(data::SourceHit::Resolved(book, page, rects)) => {
                if !self.reading.as_ref().is_some_and(|r| self.open && r.book.id == book) {
                    self.open_book(snap, book);
                }
                let Some(r) = self.reading.as_mut().filter(|r| r.book.id == book) else { return false };
                r.goto(node, page, rects);
                true
            }
            Some(data::SourceHit::PendingEpub(book)) => {
                if !self.reading.as_ref().is_some_and(|r| self.open && r.book.id == book) {
                    self.open_book(snap, book);
                }
                if self.reading.as_ref().is_some_and(|r| self.open && r.book.id == book) {
                    self.pending_goto = Some(node);
                    true
                } else {
                    false
                }
            }
            None => false,
        }
    }

    /// 刚摘的卡已经在这份快照里有位置：交给白板页面对过去（含读书白板等架子框内实例；白板画的那份快照可能晚一帧，找不到就下帧再找）。
    pub fn take_placed(&mut self, snap: &Snapshot) -> Option<Id> {
        let node = self.placed?;
        let on_board = kb_domain::board::placed(snap, node).next().is_some()
            || snap.instances.iter().any(|i| i.node == node && i.parent.is_some());
        on_board.then(|| self.placed.take()).flatten()
    }

    /// 退出阅读页 / 退回书架时，若当前白板停在临时打开的读书白板单张上，需要关掉回到原地图。
    pub fn take_close_sheet(&mut self) -> bool {
        std::mem::take(&mut self.close_sheet)
    }

    /// 提交一笔框选截图任务给文档线程裁出高清 PNG。
    fn submit_crop(&mut self, book: Id, mut job: book::CropJob) {
        let path = self.paths.lock().expect("paths").get(&book.to_string()).cloned();
        let Some(path) = path.filter(|_| !self.docs.get(&book).is_some_and(|d| d.epub.is_some())) else {
            self.card_tags.remove(&job.tag);
            self.fixed_tags.remove(&job.tag);
            self.effects.push(Effect::Say("找不到原文，无法截取图片".into(), Tail::Plain));
            return;
        };
        if job.tag == 0 && (job.open_note || job.args["flashcard"].as_bool() == Some(true)) {
            let tag = self.next_token;
            self.next_token += 1;
            job.tag = tag;
            if job.open_note { self.open_after = Some(tag); } else { self.card_tags.insert(tag); }
        }
        let token = self.next_token;
        self.next_token += 1;
        let (page, rect) = (job.page, job.rect);
        self.pending_crops.insert(token, job);
        self.client.crop(token, path, page, rect, 1200);
    }

    /// 提交一次书内搜索（EPUB 在已分页的文字层上同步搜索，PDF 交给文档线程）。
    fn submit_search(&mut self, book: Id, query: String) {
        if let Some(lay) = self.docs.get(&book).and_then(|d| d.epub_lay.clone()) {
            let hits = lay.search(&query);
            if let Some(r) = self.reading.as_mut().filter(|r| r.book.id == book) {
                r.set_search_hits(query, hits);
            }
            return;
        }
        let Some(path) = self.paths.lock().expect("paths").get(&book.to_string()).cloned() else { return };
        let token = self.next_token;
        self.next_token += 1;
        self.search_token = token;
        self.client.search(token, path, query);
    }

    /// 根据当前主题与字号同步当前打开 EPUB 的矢量分页产物（未打开的书在书架上只取封面，不主线程预排版）。
    fn sync_epubs(&mut self, theme: &kb_theme::Theme) {
        let Some(active) = self.reading.as_ref().map(|r| r.book.id) else { return };
        let Some(doc) = self.docs.get_mut(&active) else { return };
        let Some(eb) = doc.epub.as_ref() else { return };
        let tkey = epub_lay::theme_key(theme, self.epub_step);
        if doc.epub_lay.is_none() || doc.epub_key != Some(tkey) {
            let scale = epub_lay::font_scale(self.epub_step);
            let lay = Arc::new(epub_lay::paginate(eb, theme, scale));
            doc.epub_lay = Some(lay.clone());
            doc.epub_key = Some(tkey);
            if let Some(cfi) = self.reanchor_cfi.take()
                && let Some(r) = self.reading.as_mut()
                && let Some(page) = lay.page_for_cfi(&cfi)
            {
                r.jump_to_page(page);
            }
        }
    }

    /// 收文档线程的回信：页尺寸 + 目录、EPUB 结构、文字层、框选截图 PNG、书内搜索结果。
    fn poll(&mut self, text_cap: usize) {
        let ids_by_path = |paths: &Paths, docs: &HashMap<Id, Doc>, book: &kb_reader::Book| -> Vec<Id> {
            paths
                .lock()
                .expect("paths")
                .iter()
                .filter(|(_, p)| *p == book)
                .filter_map(|(id, _)| id.parse::<Id>().ok())
                .filter(|id| docs.contains_key(id))
                .collect()
        };
        while let Ok(reply) = self.replies.try_recv() {
            match reply {
                Reply::Opened { book, sizes, outline } => {
                    let ids = ids_by_path(&self.paths, &self.docs, &book);
                    if ids.is_empty() {
                        continue;
                    }
                    let sizes = sizes.inspect_err(|e| eprintln!("书打不开：{e}")).unwrap_or_default();
                    for id in ids {
                        let doc = self.docs.entry(id).or_default();
                        doc.has_cover = !sizes.is_empty();
                        doc.sizes = Some(sizes.clone());
                        doc.outline = outline.clone();
                    }
                }
                Reply::Epub { book, doc: res } => {
                    let ids = ids_by_path(&self.paths, &self.docs, &book);
                    if ids.is_empty() {
                        continue;
                    }
                    match res {
                        Ok(eb) => {
                            for id in ids {
                                let doc = self.docs.entry(id).or_default();
                                doc.has_cover = eb.has_cover;
                                doc.epub = Some(eb.clone());
                                doc.epub_lay = None;
                                doc.epub_key = None;
                                doc.sizes = Some(Vec::new());
                            }
                        }
                        Err(e) => {
                            eprintln!("EPUB 打不开：{e}");
                            for id in ids {
                                let doc = self.docs.entry(id).or_default();
                                doc.has_cover = false;
                                doc.epub = None;
                                doc.sizes = Some(Vec::new());
                            }
                        }
                    }
                }
                Reply::Text { want, layer } => {
                    let ids = ids_by_path(&self.paths, &self.docs, &want.book);
                    if ids.is_empty() {
                        continue;
                    }
                    let layer = layer.inspect_err(|e| eprintln!("文字层取不到：{e}")).unwrap_or_default();
                    for id in ids {
                        let doc = self.docs.entry(id).or_default();
                        doc.asked.remove(&want.page);
                        doc.layers.insert(want.page, layer.clone());
                        doc.stamp.insert(want.page, self.tick);
                        while doc.layers.len() > text_cap.max(1) {
                            let Some(old) = doc.stamp.iter().filter(|(p, _)| doc.layers.contains_key(p)).min_by_key(|(_, t)| **t).map(|(p, _)| *p) else { break };
                            doc.layers.remove(&old);
                            doc.stamp.remove(&old);
                        }
                    }
                }
                Reply::Cropped { token, png } => {
                    let Some(job) = self.pending_crops.remove(&token) else { continue };
                    match png {
                        Ok(png) => {
                            if let Some(intent) = job.copy_intent {
                                self.out.push(Request::CopyCrop(png, intent));
                                continue;
                            }
                            let name = format!("excerpt-p{}-{token}.png", job.page + 1);
                            self.out.push(Request::ExcerptImage { name, png, args: job.args, tag: job.tag });
                        }
                        Err(e) => {
                            self.card_tags.remove(&job.tag);
                            self.fixed_tags.remove(&job.tag);
                            if self.open_after == Some(job.tag) { self.open_after = None; }
                            self.effects.push(Effect::Say(format!("框选截图失败：{e}"), Tail::Plain));
                        }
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

    /// 交上看得见的页还缺的文字层（整份换掉上次交的；EPUB 已内置文字层，直接跳过）。
    fn want_text(&mut self, book: Id, pages: &[u32]) {
        let tick = self.tick;
        if self.shown != Some(book) {
            // 换了书：清掉上一本书缓存的逐页文字层（EPUB 文字层由 `epub_lay` 单独持有）。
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
        if doc.epub.is_some() {
            return;
        }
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
        let active = self.reading.as_ref().map(|r| r.book.id);
        self.docs.iter().any(|(id, d)| {
            d.sizes.is_none()
                || !d.asked.is_empty()
                || (Some(*id) == active && d.epub.is_some() && d.epub_lay.is_none())
        }) || !self.pending_crops.is_empty()
            || self.pending_goto.is_some()
    }

    #[cfg(feature = "shots")]
    pub fn epub_layer(&self, book: Id, page: u32) -> Option<(&TextLayer, [f32; 2])> {
        let d = self.docs.get(&book)?;
        let lay = d.epub_lay.as_ref()?;
        Some((lay.layers.get(&page)?, *lay.sizes.get(page as usize)?))
    }

    #[cfg(feature = "shots")]
    pub fn reading_mut(&mut self) -> Option<&mut Reading> {
        self.reading.as_mut()
    }

    #[cfg(feature = "shots")]
    pub fn shelf_book_rect(&self, book: Id) -> Option<kb_scene::draw::Rect> {
        self.shelf.book_rect(book)
    }

    #[cfg(feature = "shots")]
    pub fn shelf_menu_rect(&self) -> Option<kb_scene::draw::Rect> {
        self.shelf.menu_rect()
    }
}

/// 识别普通摘录和 AI 从摘录派生的闪卡。聊天轮次和已删除书不显示「原文」。
pub(crate) fn study_excerpt(snap: &Snapshot, node: Id) -> Option<Id> {
    use kb_domain::{RelationKind, deck};
    let source = RelationKind::Semantic(deck::SOURCE.into());
    std::iter::once(node).chain(snap.relations.iter()
        .filter(|r| r.live() && r.from == node && r.kind == source)
        .map(|r| r.to))
        .find(|id| {
            if !snap.nodes.get(id).is_some_and(|n| !n.status.retired()) || !snap.props.contains_key(id) { return false; }
            let book = match data::source_with(snap, *id, |_| None) {
                Some(data::SourceHit::Resolved(b, ..) | data::SourceHit::PendingEpub(b)) => b,
                None => return false,
            };
            snap.nodes.get(&book).is_some_and(|n| !n.status.retired())
        })
}

impl Overlay for ReadPage {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        self.from_study = false;
        self.open = false;
        if self.reading.take().is_some() {
            self.close_sheet = true;
        }
        self.shelf.blur();
        self.board = None;
        self.placed = None;
        self.pending_goto = None;
        self.reanchor_cfi = None;
    }

    /// 书架在盖层那一格；读书时沉浸，在编辑页那一层（聊天叫出来时仍在它上面）。
    fn layer(&self) -> Layer {
        if self.zen() { PAGE } else { COVER }
    }

    /// 画这一帧（书架在收集盒那一格，阅读页在编辑页那一层）；返回还要不要接着画（过渡在走、文档线程还有活没回来）。
    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        if self.main_board != f.settings.space.default_board {
            self.main_board.clone_from(&f.settings.space.default_board);
            if let Some(r) = self.reading.as_mut() {
                r.main_board.clone_from(&self.main_board);
            }
        }
        self.poll(f.theme.ui.read.text_cap as usize);
        self.tick += 1;
        let books = self.cache.books(f.snap, &self.recent_reads);
        self.ensure(f.root, &books);
        self.sync_epubs(f.theme);
        if let Some(node) = self.pending_goto {
            match data::source_with(f.snap, node, |b| self.docs.get(&b).and_then(|d| d.epub_lay.as_deref())) {
                Some(data::SourceHit::PendingEpub(book)) if self.reading.as_ref().is_some_and(|r| r.book.id == book) => {}
                Some(data::SourceHit::Resolved(book, page, rects)) if self.reading.as_ref().is_some_and(|r| r.book.id == book) => {
                    if let Some(r) = self.reading.as_mut() {
                        r.goto(node, page, rects);
                    }
                    self.pending_goto = None;
                }
                _ => self.pending_goto = None,
            }
        }
        let pages = |docs: &HashMap<Id, Doc>, id: Id| {
            docs.get(&id).map_or(0, |d| d.epub_lay.as_deref().map_or_else(|| d.sizes.as_ref().map_or(0, Vec::len), |l| l.sizes.len()))
        };
        let busy = match self.reading.as_mut() {
            None => {
                let counts: Vec<usize> = books.iter().map(|b| pages(&self.docs, b.id)).collect();
                let covers: Vec<bool> = books.iter().map(|b| self.docs.get(&b.id).is_some_and(|d| d.has_cover)).collect();
                let progress: Vec<f32> = books
                    .iter()
                    .zip(&counts)
                    .map(|(b, &total)| {
                        if b.status == data::BookStatus::Reading {
                            self.read_positions
                                .get(&b.id)
                                .copied()
                                .filter(|&p| p > 1 && total > 1)
                                .map_or(0.0, |p| (p as f32 / total as f32).clamp(0.0, 1.0))
                        } else {
                            0.0
                        }
                    })
                    .collect();
                self.shelf.frame(ui, f, &books, &progress, &covers)
            }
            Some(r) => {
                let empty = HashMap::new();
                let (sizes, layers, outline, epub_lay) = self.docs.get(&r.book.id).map_or(
                    (&[][..], &empty, &[][..], None),
                    |d| match d.epub_lay.as_deref() {
                        Some(lay) => (lay.sizes.as_slice(), &lay.layers, lay.outline.as_slice(), Some(lay)),
                        None => (d.sizes.as_deref().unwrap_or(&[]), &d.layers, d.outline.as_slice(), None),
                    },
                );
                let epub_pair = self.docs.get(&r.book.id).and_then(|d| d.epub_key).zip(epub_lay);
                let marks = self.cache.marks(f.snap, r.book.id, epub_pair);
                let has_excerpts = !marks.is_empty() || !self.cache.excerpt_ids(f.snap, r.book.id).is_empty();
                let drawn = r.frame(ui, f, sizes, layers, &marks, outline, has_excerpts, epub_lay);
                for req in drawn.requests {
                    match req {
                        // 选中即摘或「制卡」发出的摘录带标签，回信才认得它。
                        Request::Act("excerpt", args, _) if drawn.picked => {
                            let tag = self.next_token;
                            self.next_token += 1;
                            self.pick_tag.set(tag);
                            self.out.push(Request::Act("excerpt", args, tag));
                        }
                        Request::Act("excerpt", args, _) if args["flashcard"].as_bool() == Some(true) => {
                            let tag = self.next_token;
                            self.next_token += 1;
                            self.card_tags.insert(tag);
                            self.out.push(Request::Act("excerpt", args, tag));
                        }
                        Request::Reading(Some((book_id, cur))) => {
                            self.read_positions.insert(book_id, cur);
                            self.out.push(Request::Reading(Some((book_id, cur))));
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

    /// kb-ui 的事件（摆完之后才有）：书架封面下的钮打开那本，阅读页的返回回书架、"摘"/"注"/"制卡"发命令、开关右侧分屏白板。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        if self.main_board != f.settings.space.default_board {
            self.main_board.clone_from(&f.settings.space.default_board);
            if let Some(r) = self.reading.as_mut() {
                r.main_board.clone_from(&self.main_board);
            }
        }
        match self.reading.as_mut() {
            Some(r) => {
                let bid = r.book.id;
                let (outline, epub_pair) = self.docs.get(&bid).map_or(
                    (&[][..], None),
                    |d| {
                        let outline = d.epub_lay.as_deref().map_or(d.outline.as_slice(), |l| l.outline.as_slice());
                        (outline, d.epub_key.zip(d.epub_lay.as_deref()))
                    },
                );
                let marks = self.cache.marks(f.snap, bid, epub_pair);
                let h = r.handle(events, f.snap, outline, &marks);
                if let Some((req, open_note)) = h.excerpt {
                    match req {
                        Request::Act("excerpt", args, _) if open_note => {
                            let tag = self.next_token;
                            self.next_token += 1;
                            self.open_after = Some(tag);
                            self.out.push(Request::Act("excerpt", args, tag));
                        }
                        Request::Act("excerpt", args, _) if args["flashcard"].as_bool() == Some(true) => {
                            let tag = self.next_token;
                            self.next_token += 1;
                            self.card_tags.insert(tag);
                            self.out.push(Request::Act("excerpt", args, tag));
                        }
                        Request::Reading(Some((book_id, cur))) => {
                            self.read_positions.insert(book_id, cur);
                            self.out.push(Request::Reading(Some((book_id, cur))));
                        }
                        req => self.out.push(req),
                    }
                }
                if let Some(text) = h.copy_text {
                    let msg = if crate::paste::copy_text(&text) { "已复制" } else { "复制失败，请重试" };
                    self.effects.push(Effect::Say(msg.into(), Tail::Plain));
                }
                if h.ai_cards {
                    let excerpts = self.cache.excerpt_ids(f.snap, bid).to_vec();
                    if !excerpts.is_empty() {
                        self.effects.push(Effect::BookCards { title: r.book.title.clone(), excerpts });
                    }
                }
                if let Some(step) = h.font_step {
                    record_font_step(&mut self.epub_step, &mut self.reanchor_cfi, self.docs.get(&bid), r, step);
                }
                if let Some(on) = h.pick {
                    self.pick = on;
                    self.out.push(Request::ReadPick(on));
                }
                let crop_job = h.crop;
                if h.open_board {
                    let next_full = !r.full;
                    r.set_full(next_full);
                    if !next_full {
                        let book_title = r.book.title.clone();
                        let target = r.target.clone();
                        if let Some(sp) = target_space(f.snap, &f.settings.space.default_board, bid, &book_title, &target) {
                            self.close_sheet = false;
                            self.effects.push(Effect::PanBoard(sp));
                        } else {
                            self.close_sheet = true;
                        }
                    }
                }
                if let Some(node) = h.focus_card {
                    self.board = Some(node);
                }
                if h.back {
                    self.reading = None;
                    self.board = None;
                    self.placed = None;
                    self.pending_goto = None;
                    self.reanchor_cfi = None;
                    self.close_sheet = true;
                    self.out.push(Request::Reading(None));
                }
                if let Some(job) = crop_job {
                    self.submit_crop(bid, job);
                }
            }
            None => {
                let books = self.cache.books(f.snap, &self.recent_reads);
                if let Some(book) = self.shelf.handle(events, &books, f.import) {
                    self.open_book(f.snap, book);
                }
                self.out.append(&mut self.shelf.requests);
                self.effects.append(&mut self.shelf.effects);
            }
        }
    }

    fn back(&mut self) -> bool {
        let Some(r) = self.reading.as_mut() else { return self.shelf.escape() };
        if !r.escape() {
            self.reading = None;
            self.board = None;
            self.placed = None;
            self.pending_goto = None;
            self.reanchor_cfi = None;
            self.close_sheet = true;
            self.out.push(Request::Reading(None));
        }
        true
    }

    fn blur(&mut self) {
        self.shelf.blur();
    }

    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        if let Some(r) = self.reading.as_mut() {
            let (copied, crop) = r.field(ctx, f, &mut self.out);
            if copied {
                self.effects.push(Effect::Say("已复制".into(), Tail::Plain));
            }
            let bid = r.book.id;
            if let Some(step) = r.handle_font_keys(ctx, f.floats) {
                record_font_step(&mut self.epub_step, &mut self.reanchor_cfi, self.docs.get(&bid), r, step);
            }
            if let Some(job) = crop { self.submit_crop(bid, job); }
        } else {
            self.shelf.field(ctx, f);
            self.out.append(&mut self.shelf.requests);
        }
    }

    fn undo(&self) -> bool {
        self.open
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
            let marks = crate::panel_rows::read_marks(v);
            self.recent_reads = v.as_array().into_iter().flatten().filter_map(|m| m["book"].as_str()?.parse().ok()).collect();
            self.read_positions = marks.iter().copied().collect();
            if let Some(r) = self.reading.as_mut() {
                r.resume(marks.iter().find(|(book, _)| *book == r.book.id).map(|m| m.1));
            }
        }
        // 成败都要认标签（失败的回信没有 id），免得标签留着，被后来的普通摘录借用。
        let picked = name == "excerpt" && self.pick_tag.take(tag);
        let card = name == "excerpt" && self.card_tags.remove(&tag);
        let fixed = name == "excerpt" && self.fixed_tags.remove(&tag);
        let open = name == "excerpt" && self.open_after == Some(tag);
        if open { self.open_after = None; }
        if name == "excerpt" && let Some(error) = v["error"].as_str() {
            self.effects.push(Effect::Say(error.to_owned(), Tail::Plain));
            return;
        }
        if name == "excerpt"
            && let Some(id) = v["id"].as_str().and_then(|s| s.parse().ok())
        {
            let on_board = v["instance"].is_string();
            self.placed = (on_board && !fixed && self.half()).then_some(id);
            if open {
                self.effects.push(Effect::Open(id, crate::page_doc::Origin::Inbox));
            } else {
                let text = if card { "已制成闪卡" } else if picked { "已摘录" } else if on_board { "已摘到白板" } else { "已存入收集盒" };
                let view = crate::float_window::Peek::Card(id);
                self.effects.push(Effect::Saved(crate::notice::Receipt::new(text, Some(view), v)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{
        Id, Instance, Node, Relation, RelationKind, Snapshot, Status,
        board::{self, Space},
        demo, excerpt, shelf,
        view::Feeds,
    };
    use kb_ui::{Event, Input, UiState, id::Id as UiId};

    use super::{BoardTarget, ReadPage, SideSwitch};
    use crate::{
        ai::AiInfo,
        board_picker::BoardPicker,
        books::Books,
        comps::Parsed,
        overlays::{Effect, Overlay, PageIn},
        transfer::Phase,
    };

    fn book_node(id: u128, title: &str, file: &str) -> (Id, Node) {
        (Id(id), Node { id: Id(id), kind: "note".into(), status: Status::Confirmed, title: title.into(), body: format!("[{title}](../files/{file})\n"), aliases: vec![] })
    }

    fn test_snap() -> Arc<Snapshot> {
        let mut snap = Snapshot::default();
        snap.regions.insert(Id(1), kb_domain::Region { id: Id(1), name: "main".into(), bounds: [0.0; 4], style: None, page: None });
        snap.regions.insert(shelf::ID, shelf::region());
        let (b1_id, b1) = book_node(10, "置身事内", "b1.pdf");
        let (b2_id, b2) = book_node(30, "新书", "b2.pdf");
        snap.nodes.insert(b1_id, b1);
        snap.nodes.insert(b2_id, b2);
        // 第一本书的读书白板框在架子上，含一张摘录卡。
        snap.nodes.insert(Id(11), Node { id: Id(11), kind: board::KIND.into(), status: Status::Draft, title: "置身事内".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(110), node: Id(11), region: shelf::ID, parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None });
        snap.nodes.insert(Id(12), Node { id: Id(12), kind: "note".into(), status: Status::Draft, title: String::new(), body: "> 摘录\n".into(), aliases: vec![] });
        snap.relations.push(Relation::new(Id(12), b1_id, RelationKind::Semantic(excerpt::RELATION.into())));
        snap.instances.push(Instance { id: Id(120), node: Id(12), region: shelf::ID, parent: Some(Id(110)), pos: [0.0; 2], size: None, style: None, pad: None, z: None });
        // 一张摆在主地图上的摘录卡，和一张仅收回架子的单卡。
        snap.nodes.insert(Id(13), Node { id: Id(13), kind: "note".into(), status: Status::Draft, title: String::new(), body: "> 主图摘录\n".into(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(130), node: Id(13), region: Id(1), parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None });
        snap.nodes.insert(Id(14), Node { id: Id(14), kind: "note".into(), status: Status::Draft, title: "架上单卡".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(140), node: Id(14), region: shelf::ID, parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None });
        // 一块演示板（过去会误触发浮动弹窗）。
        snap.nodes.insert(Id(20), Node { id: Id(20), kind: demo::KIND.into(), status: Status::Confirmed, title: "演示板".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(200), node: Id(20), region: Id(1), parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None });
        snap.instances.sort_by_key(|i| i.id);
        Arc::new(snap)
    }

    #[test]
    fn board_open_toggles_split_and_pans_target_without_floating_popup() {
        let snap = test_snap();
        let theme = kb_theme::load(&[]).expect("内置主题");
        let input = Input::default();
        let feeds = Feeds::default();
        let comps = Parsed::default();
        let settings = Arc::new(crate::vault::default_settings());
        let ai = AiInfo::default();
        let import = Phase::Idle;
        let space = crate::vault::space(&settings);
        let page_in = PageIn {
            theme: &theme,
            snap: &snap,
            area: [0.0, 0.0, 1280.0, 800.0],
            win: [1280.0, 800.0],
            input: &input,
            pointer: None,
            dpr: 1.0,
            now: 0.0,
            unix: 0,
            reduced: true,
            root: None,
            feeds: &feeds,
            feeds_rev: 0,
            comps: &comps,
            cfg: &settings.page,
            settings: &settings,
            space,
            today: "",
            ai: &ai,
            import: &import,
            floats: false,
        };

        let mut read = ReadPage::new(Books::start(crate::books::start_reader()).reading(|| {}));
        read.open_book(&snap, Id(10));
        assert!(read.zen() && read.half());
        let effects = read.take();
        assert!(effects.iter().any(|e| matches!(e, Effect::PanBoard(Space::Frame { region, frame }) if *region == shelf::ID && *frame == Id(110))));

        // 点顶栏「本书白板」切换成全屏阅读：不再发 PanBoard。
        let board_btn = UiId::new("read_book").part("board_open");
        read.handle(&[Event::Clicked(board_btn)], &page_in);
        assert!(!read.half());
        let effects = read.take();
        assert!(!effects.iter().any(|e| matches!(e, Effect::PanBoard(_))));

        // 再点切回左右分屏：右侧直接对准当前目标白板（本书读书白板框）。
        read.handle(&[Event::Clicked(board_btn)], &page_in);
        assert!(read.half());
        let effects = read.take();
        assert!(effects.iter().any(|e| matches!(e, Effect::PanBoard(Space::Frame { region, frame }) if *region == shelf::ID && *frame == Id(110))));

        // 切到主白板或演示板后做全屏 <-> 分屏切换，同样统一走分屏 PanBoard。
        read.set_board_target(BoardTarget::Main);
        read.set_full(true);
        read.handle(&[Event::Clicked(board_btn)], &page_in);
        assert!(read.half());
        assert!(read.take().iter().any(|e| matches!(e, Effect::PanBoard(Space::Root(r)) if *r == Id(1))));

        read.set_board_target(BoardTarget::Board { id: Id(200), name: "演示板".into() });
        read.set_full(true);
        read.handle(&[Event::Clicked(board_btn)], &page_in);
        assert!(read.half());
        let effects = read.take();
        assert!(effects.iter().any(|e| matches!(e, Effect::PanBoard(Space::Frame { region, frame }) if *region == Id(1) && *frame == Id(200))));

        // 退回书架会标记关闭临时读书白板单张；没有读书白板的新书默认把右侧对准主白板。
        assert!(read.back());
        assert!(!read.zen() && read.take_close_sheet());
        read.open_book(&snap, Id(30));
        assert!(!read.take_close_sheet());
        assert!(read.take().iter().any(|e| matches!(e, Effect::PanBoard(Space::Root(r)) if *r == Id(1))));
    }

    #[test]
    fn take_placed_and_side_switch_work_for_book_frame_and_split_mode() {
        use crate::{layers::{self, Pass}, page::Nav};

        let snap = test_snap();
        let theme = kb_theme::load(&[]).expect("内置主题");
        let settings = crate::vault::default_settings();
        let mut read = ReadPage::new(Books::start(crate::books::start_reader()).reading(|| {}));
        read.open_book(&snap, Id(10));

        // 读书白板框内摘录（shelf + parent）、主图摘录都能认出；架上孤立单卡不能认成已上板。
        read.placed = Some(Id(12));
        assert_eq!(read.take_placed(&snap), Some(Id(12)));
        read.placed = Some(Id(13));
        assert_eq!(read.take_placed(&snap), Some(Id(13)));
        read.placed = Some(Id(14));
        assert_eq!(read.take_placed(&snap), None);

        // side_switch 在半屏时显示，铺满时不显示。
        let input = Input::default();
        let (mut state, mut nav) = (UiState::default(), Nav::new());
        let mut picker = BoardPicker::new("test_read_switch");
        let mut rect = [0.0; 4];
        let win = [1280.0, 800.0];
        let side_in = SideSwitch { theme: &theme, snap: &snap, space: crate::vault::space(&settings), main: "main", win, dpr: 1.0, pointer: None };
        let pass = Pass { theme: &theme, input: &input, dpr: 1.0, now: 0.0, reduced: true, win, search: None, zen: true, peek: false };
        let (_, out) = layers::run(&pass, &mut state, &mut nav, |ui| _ = read.side_switch(ui, &mut picker, &mut rect, &side_in));
        assert!(rect[2] > rect[0] && !out.list.items.is_empty());

        read.set_full(true);
        let mut rect_full = [0.0; 4];
        let mut shown = true;
        let _ = layers::run(&pass, &mut state, &mut nav, |ui| shown = read.side_switch(ui, &mut picker, &mut rect_full, &side_in));
        assert!(!shown && rect_full == [0.0; 4]);
    }

    #[test]
    fn card_tag_reply_and_ai_cards_effect_respect_book_excerpts() {
        use serde_json::json;

        let snap = test_snap();
        let theme = kb_theme::load(&[]).expect("内置主题");
        let input = Input::default();
        let feeds = Feeds::default();
        let comps = Parsed::default();
        let settings = Arc::new(crate::vault::default_settings());
        let ai = AiInfo::default();
        let import = Phase::Idle;
        let space = crate::vault::space(&settings);
        let page_in = PageIn {
            theme: &theme,
            snap: &snap,
            area: [0.0, 0.0, 1280.0, 800.0],
            win: [1280.0, 800.0],
            input: &input,
            pointer: None,
            dpr: 1.0,
            now: 0.0,
            unix: 0,
            reduced: true,
            root: None,
            feeds: &feeds,
            feeds_rev: 0,
            comps: &comps,
            cfg: &settings.page,
            settings: &settings,
            space,
            today: "",
            ai: &ai,
            import: &import,
            floats: false,
        };

        let mut read = ReadPage::new(Books::start(crate::books::start_reader()).reading(|| {}));
        // 有摘录的书 Id(10)：点击 ai_cards 应发出带这本书摘录 id 列表的 BookCards。
        read.open_book(&snap, Id(10));
        let _ = read.take();
        let ai_btn = UiId::new("read_book").part("ai_cards");
        read.handle(&[Event::Clicked(ai_btn)], &page_in);
        let effects = read.take();
        assert!(effects.iter().any(|e| matches!(e, Effect::BookCards { title, excerpts } if title == "置身事内" && excerpts == &[Id(12)])));

        // 无摘录的书 Id(30)：即使收到事件也不应发出 BookCards。
        read.open_book(&snap, Id(30));
        let _ = read.take();
        read.handle(&[Event::Clicked(ai_btn)], &page_in);
        assert!(read.take().is_empty());

        // 查看、撤销绑定当次回包，连续摘录不会借用下一张的 id。
        read.open_after = Some(78);
        read.card_tags.insert(77);
        read.reply("excerpt", &json!({ "id": Id(901).to_string(), "op": "op-901" }), 77);
        let effects = read.take();
        assert!(effects.iter().any(|e| matches!(e, Effect::Saved(r) if r.text == "已制成闪卡" && r.op.as_deref() == Some("op-901") && matches!(r.view, Some(crate::float_window::Peek::Card(Id(901)))))));

        assert_eq!(read.open_after, Some(78));
        read.reply("excerpt", &json!({ "id": Id(903).to_string() }), 78);
        assert!(read.take().iter().any(|e| matches!(e, Effect::Open(Id(903), _))));
        read.open_after = Some(79);
        read.reply("excerpt", &json!({ "error": "摘录失败" }), 79);
        assert_eq!(read.open_after, None);
        assert!(read.take().iter().any(|e| matches!(e, Effect::Say(msg, _) if msg == "摘录失败")));
        read.reply("excerpt", &json!({ "id": Id(904).to_string() }), 0);
        assert!(read.take().iter().any(|e| matches!(e, Effect::Saved(r) if r.text == "已存入收集盒" && r.op.is_none())));
        assert_eq!(read.placed, None);
        read.reply("excerpt", &json!({ "id": Id(902).to_string(), "instance": Id(9902).to_string() }), 0);
        let effects = read.take();
        assert!(effects.iter().any(|e| matches!(e, Effect::Saved(r) if r.text == "已摘到白板" && matches!(r.view, Some(crate::float_window::Peek::Card(Id(902)))))));
    }

    #[test]
    fn epub_font_step_repaginates_and_preserves_paragraph_and_session_step() {
        use kb_reader::{EpubBlock, EpubBook, EpubChapter, EpubToc};

        let mut snap_data = (*test_snap()).clone();
        let eb1 = Id(50);
        let eb2 = Id(51);
        snap_data.nodes.insert(eb1, Node { id: eb1, kind: "note".into(), status: Status::Confirmed, title: "认知与设计".into(), body: "[认知与设计](../files/a.epub)\n".into(), aliases: vec![] });
        snap_data.nodes.insert(eb2, Node { id: eb2, kind: "note".into(), status: Status::Confirmed, title: "第二本 EPUB".into(), body: "[第二本 EPUB](../files/b.epub)\n".into(), aliases: vec![] });
        let snap = Arc::new(snap_data);

        let theme = kb_theme::load(&[]).expect("内置主题");
        let input = Input::default();
        let feeds = Feeds::default();
        let comps = Parsed::default();
        let settings = Arc::new(crate::vault::default_settings());
        let ai = AiInfo::default();
        let import = Phase::Idle;
        let space = crate::vault::space(&settings);
        let page_in = PageIn {
            theme: &theme,
            snap: &snap,
            area: [0.0, 0.0, 1280.0, 800.0],
            win: [1280.0, 800.0],
            input: &input,
            pointer: None,
            dpr: 1.0,
            now: 0.0,
            unix: 0,
            reduced: true,
            root: None,
            feeds: &feeds,
            feeds_rev: 0,
            comps: &comps,
            cfg: &settings.page,
            settings: &settings,
            space,
            today: "",
            ai: &ai,
            import: &import,
            floats: false,
        };

        let long_para = "知识不是孤立的点，而是在阅读、摘录、连接和卡片重排里不断生长出的结构网络。".repeat(12);
        let book = Arc::new(EpubBook {
            title: Some("认知与设计".into()),
            author: None,
            has_cover: false,
            chapters: vec![
                EpubChapter {
                    index: 0,
                    title: Some("第一章".into()),
                    href: "ch1.xhtml".into(),
                    blocks: vec![
                        EpubBlock::Heading { level: 1, text: "第一章".into(), cfi: "epubcfi(/6/2!/4/2)".into() },
                        EpubBlock::Paragraph { text: long_para.clone(), cfi: "epubcfi(/6/2!/4/4)".into() },
                    ],
                },
                EpubChapter {
                    index: 1,
                    title: Some("第二章".into()),
                    href: "ch2.xhtml".into(),
                    blocks: vec![
                        EpubBlock::Heading { level: 1, text: "第二章".into(), cfi: "epubcfi(/6/4!/4/2)".into() },
                        EpubBlock::Paragraph { text: long_para, cfi: "epubcfi(/6/4!/4/4)".into() },
                    ],
                },
            ],
            toc: vec![
                EpubToc { title: "第一章".into(), level: 1, chapter: 0 },
                EpubToc { title: "第二章".into(), level: 1, chapter: 1 },
            ],
        });

        let mut read = ReadPage::new(Books::start(crate::books::start_reader()).reading(|| {}));
        read.docs.insert(eb1, super::Doc { epub: Some(book), ..super::Doc::default() });
        read.open_book(&snap, eb1);
        read.sync_epubs(&theme);

        // 停在第二章首页（paged 模式），点 5 次 A+ 放大字号：总页数增加且重排后仍落在第二章所在页。
        let ch2_page_before = read.docs[&eb1].epub_lay.as_ref().unwrap().outline[1].page;
        let ch2_cfi = read.docs[&eb1].epub_lay.as_ref().unwrap().page_cfi(ch2_page_before).unwrap().to_string();
        let r = read.reading.as_mut().unwrap();
        r.paged = true;
        r.current_page = ch2_page_before;
        r.current_cfi = Some(ch2_cfi.clone());

        let up_btn = UiId::new("read_book").part("font_up");
        for _ in 0..5 {
            read.handle(&[Event::Clicked(up_btn)], &page_in);
        }
        assert_eq!(read.epub_step, 5);
        assert_eq!(read.reanchor_cfi.as_deref(), Some(ch2_cfi.as_str()));

        read.sync_epubs(&theme);
        let lay_after = read.docs[&eb1].epub_lay.as_ref().unwrap();
        assert_eq!(read.reanchor_cfi, None);
        assert_eq!(read.reading.as_ref().unwrap().current_page, lay_after.page_for_cfi(&ch2_cfi).unwrap());

        // 同会话内再开另一本 EPUB 时保留刚才的字号步进档。
        read.open_book(&snap, eb2);
        assert_eq!(read.reading.as_ref().unwrap().font_step, 5);
    }

    #[test]
    fn readings_reply_populates_positions_and_epub_font_keys_reanchor_or_reset() {
        use kb_reader::{EpubBlock, EpubBook, EpubChapter};
        use serde_json::json;

        let mut snap_data = (*test_snap()).clone();
        let eb = Id(60);
        snap_data.nodes.insert(eb, Node { id: eb, kind: "note".into(), status: Status::Confirmed, title: "键盘字号".into(), body: "[键盘字号](../files/k.epub)\n".into(), aliases: vec![] });
        let snap = Arc::new(snap_data);

        let theme = kb_theme::load(&[]).expect("内置主题");
        let input = Input::default();
        let feeds = Feeds::default();
        let comps = Parsed::default();
        let settings = Arc::new(crate::vault::default_settings());
        let ai = AiInfo::default();
        let import = Phase::Idle;
        let space = crate::vault::space(&settings);
        let page_in = PageIn {
            theme: &theme,
            snap: &snap,
            area: [0.0, 0.0, 1280.0, 800.0],
            win: [1280.0, 800.0],
            input: &input,
            pointer: None,
            dpr: 1.0,
            now: 0.0,
            unix: 0,
            reduced: true,
            root: None,
            feeds: &feeds,
            feeds_rev: 0,
            comps: &comps,
            cfg: &settings.page,
            settings: &settings,
            space,
            today: "",
            ai: &ai,
            import: &import,
            floats: false,
        };

        let mut read = ReadPage::new(Books::start(crate::books::start_reader()).reading(|| {}));
        read.reply("readings", &json!([
            { "book": Id(10).to_string(), "position": "4" },
            { "book": eb.to_string(), "position": "1" },
        ]), 0);
        assert_eq!(read.read_positions.get(&Id(10)), Some(&4));
        assert_eq!(read.read_positions.get(&eb), Some(&1));

        // PDF 上按下 Ctrl+= 不应改字号。
        read.open_book(&snap, Id(10));
        let ctx = egui::Context::default();
        let raw_eq = egui::RawInput {
            events: vec![egui::Event::Key { key: egui::Key::Equals, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }],
            ..Default::default()
        };
        ctx.run_pass(raw_eq.clone(), |ctx| read.field(ctx, &page_in)).textures_delta.clear();
        assert_eq!(read.epub_step, 0);

        // EPUB 上：Ctrl+= / Ctrl++ 放大，Ctrl+- 缩小，Ctrl+0 归零，且保留 reanchor_cfi。
        let long_para = "阅读体验在于连贯专注与键盘流。".repeat(16);
        let book = Arc::new(EpubBook {
            title: Some("键盘字号".into()),
            author: None,
            has_cover: false,
            chapters: vec![EpubChapter {
                index: 0,
                title: Some("第一章".into()),
                href: "ch1.xhtml".into(),
                blocks: vec![
                    EpubBlock::Heading { level: 1, text: "第一章".into(), cfi: "epubcfi(/6/2!/4/2)".into() },
                    EpubBlock::Paragraph { text: long_para, cfi: "epubcfi(/6/2!/4/4)".into() },
                ],
            }],
            toc: vec![],
        });
        read.docs.insert(eb, super::Doc { epub: Some(book), ..super::Doc::default() });
        read.open_book(&snap, eb);
        read.sync_epubs(&theme);
        let cfi = read.docs[&eb].epub_lay.as_ref().unwrap().page_cfi(0).unwrap().to_string();
        read.reading.as_mut().unwrap().current_cfi = Some(cfi.clone());

        ctx.run_pass(raw_eq, |ctx| read.field(ctx, &page_in)).textures_delta.clear();
        assert_eq!(read.epub_step, 1);
        assert_eq!(read.reanchor_cfi.as_deref(), Some(cfi.as_str()));

        let raw_plus = egui::RawInput {
            events: vec![egui::Event::Key { key: egui::Key::Plus, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }],
            ..Default::default()
        };
        ctx.run_pass(raw_plus, |ctx| read.field(ctx, &page_in)).textures_delta.clear();
        assert_eq!(read.epub_step, 2);

        let raw_minus = egui::RawInput {
            events: vec![egui::Event::Key { key: egui::Key::Minus, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }],
            ..Default::default()
        };
        ctx.run_pass(raw_minus, |ctx| read.field(ctx, &page_in)).textures_delta.clear();
        assert_eq!(read.epub_step, 1);

        let raw_zero = egui::RawInput {
            events: vec![egui::Event::Key { key: egui::Key::Num0, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }],
            ..Default::default()
        };
        ctx.run_pass(raw_zero, |ctx| read.field(ctx, &page_in)).textures_delta.clear();
        assert_eq!(read.epub_step, 0);

        // 搜索框打开时不应拦截 Ctrl+=。
        read.handle(&[Event::Clicked(UiId::new("read_book").part("search"))], &page_in);
        let raw_eq2 = egui::RawInput {
            events: vec![egui::Event::Key { key: egui::Key::Equals, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND }],
            ..Default::default()
        };
        ctx.run_pass(raw_eq2, |ctx| read.field(ctx, &page_in)).textures_delta.clear();
        assert_eq!(read.epub_step, 0);
    }

    #[test]
    fn chat_turn_and_deleted_book_excerpts_do_not_hijack_goto_and_goto_beats_resume_race() {
        use kb_domain::{Relation, RelationKind, excerpt};

        let mut snap = (*test_snap()).clone();
        let ex_raw = |page, cfi: Option<&str>, turn| {
            excerpt::Excerpt { page, cfi: cfi.map(str::to_string), turn, rects: vec![], quote: String::new(), at: "2026-12-15".into(), color: None }.raw()
        };
        snap.props.insert(Id(12), vec![(excerpt::KEY.into(), ex_raw(Some(1), None, None))]);
        // 1. 导入对话的摘录卡（turn=2，无 cfi/page）：goto 必须返回 false。
        let chat = Id(70);
        let chat_ex = Id(71);
        snap.nodes.insert(chat, Node { id: chat, kind: "note".into(), status: Status::Draft, title: "AI 对话".into(), body: "## 2 · AI\n内容".into(), aliases: vec![] });
        snap.nodes.insert(chat_ex, Node { id: chat_ex, kind: "note".into(), status: Status::Draft, title: "AI 对话 #2".into(), body: "> 内容".into(), aliases: vec![] });
        snap.relations.push(Relation::new(chat_ex, chat, RelationKind::Semantic(excerpt::RELATION.into())));
        snap.props.insert(chat_ex, vec![(excerpt::KEY.into(), ex_raw(None, None, Some(2)))]);

        // 2. 原书已被删除的 EPUB 摘录卡：PendingEpub 打开失败时必须返回 false。
        let orphan_ex = Id(72);
        snap.nodes.insert(orphan_ex, Node { id: orphan_ex, kind: "note".into(), status: Status::Draft, title: "孤儿".into(), body: "> 摘".into(), aliases: vec![] });
        snap.relations.push(Relation::new(orphan_ex, Id(9999), RelationKind::Semantic(excerpt::RELATION.into())));
        snap.props.insert(orphan_ex, vec![(excerpt::KEY.into(), ex_raw(None, Some("epubcfi(/6/2!/4/2)"), None))]);

        snap.relations.push(Relation::new(Id(13), Id(12), RelationKind::Semantic(kb_domain::deck::SOURCE.into())));
        assert_eq!(super::study_excerpt(&snap, Id(12)), Some(Id(12)));
        assert_eq!(super::study_excerpt(&snap, Id(13)), Some(Id(12)));
        assert_eq!(super::study_excerpt(&snap, chat_ex), None);
        assert_eq!(super::study_excerpt(&snap, orphan_ex), None);
        let snap = Arc::new(snap);
        let mut overlays = crate::overlays::Overlays::new(ReadPage::new(Books::start(crate::books::start_reader()).reading(|| {})));
        overlays.recall.show();
        overlays.recall.study(None);
        assert!(overlays.read.study_source(&snap, Id(12)));
        overlays.recall.open = false;
        assert!(!overlays.read.half() && overlays.read.zen());
        assert!(overlays.read.back());
        overlays.resume_study();
        assert!(overlays.recall.studying() && !overlays.read.open);
        let mut read = ReadPage::new(Books::start(crate::books::start_reader()).reading(|| {}));
        assert!(!read.goto(&snap, chat_ex));
        assert!(!read.goto(&snap, orphan_ex));
        assert!(read.pending_goto.is_none());

        // 3. 回跳未打开的书：goto 后异步到达旧阅读进度不能把 place 改回 Place::Resume(old_page)。
        assert!(read.goto(&snap, Id(12)));
        let r = read.reading.as_mut().expect("已打开书 10");
        r.resume(Some(9));
        // 若被拉回 Resume(9)，再打开第 2 页会覆写为第 9 页；这里应已固定到目标页而非待恢复。
        r.paged = true;
        read.docs.insert(Id(10), super::Doc { sizes: Some(vec![[540.0, 740.0]; 10]), ..super::Doc::default() });
        let theme = kb_theme::load(&[]).expect("内置主题");
        let input = Input::default();
        let feeds = Feeds::default();
        let comps = Parsed::default();
        let settings = Arc::new(crate::vault::default_settings());
        let ai = AiInfo::default();
        let import = Phase::Idle;
        let space = crate::vault::space(&settings);
        let page_in = PageIn {
            theme: &theme,
            snap: &snap,
            area: [0.0, 0.0, 1280.0, 800.0],
            win: [1280.0, 800.0],
            input: &input,
            pointer: None,
            dpr: 1.0,
            now: 0.0,
            unix: 0,
            reduced: true,
            root: None,
            feeds: &feeds,
            feeds_rev: 0,
            comps: &comps,
            cfg: &settings.page,
            settings: &settings,
            space,
            today: "",
            ai: &ai,
            import: &import,
            floats: false,
        };
        let (mut ui_state, mut nav) = (kb_ui::UiState::default(), crate::page::Nav::new());
        let pass = crate::layers::Pass { theme: &theme, input: &input, dpr: 1.0, now: 0.0, reduced: true, win: page_in.win, search: None, zen: true, peek: false };
        let _ = crate::layers::run(&pass, &mut ui_state, &mut nav, |ui| _ = read.frame(ui, &page_in));
        assert_eq!(read.reading.as_ref().unwrap().current_page, 0);

        // 4. 书架视图允许 Ctrl+Z / Ctrl+Y 撤销重做。
        assert!(read.back());
        assert!(read.open && read.reading.is_none());
        assert!(read.undo());
    }
}
