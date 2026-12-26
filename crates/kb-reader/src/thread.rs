//! 文档线程（全程序一条，唯一持有 PDFium；docs/architecture.md 第 3 节）：从信箱收活，进优先队列（queue.rs），
//! 一次做一件最急的，回信交给提活的客户端并叫醒它。闲着时睡在信箱上，不空转。
//! 阅读页、导入管线各拿一个 `Client`；所有句柄都丢掉后线程自己退出。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    thread,
};

use image::imageops::FilterType;

use crate::{
    epub::{self, EpubBook},
    extract,
    pdf::{self, Bitmap, OutlineItem, SearchHit},
    queue::{Queue, Task},
    text::TextLayer,
    Book, Job, Want,
};

pub(crate) type EpubCache = HashMap<Book, (Arc<EpubBook>, Option<Vec<u8>>)>;

/// 文档线程的回信。错误是给人看的一句话（文件打不开、页码越界、pdfium.dll 没绑上）。
pub enum Reply {
    Opened { book: Book, sizes: Result<Vec<[f32; 2]>, String>, outline: Vec<OutlineItem> },
    Epub { book: Book, doc: Result<Arc<EpubBook>, String> },
    Page { want: Want, image: Result<Bitmap, String> },
    Text { want: Want, layer: Result<TextLayer, String> },
    /// 框选区域高清截图回信（已在文档线程编成 PNG，界面线程不碰像素）。
    Cropped { token: u64, png: Result<Vec<u8>, String> },
    /// 书内搜索回信。
    Searched { token: u64, query: String, hits: Result<Vec<SearchHit>, String> },
    /// `Job::Hash`：文件内容哈希和算哈希时的大小、修改时间。
    Hashed { want: Want, file: Result<(u64, kb_domain::extract::FileStamp), String> },
    /// `Job::Pages`：页数。
    Counted { want: Want, pages: Result<u32, String> },
    /// `Job::Extract`：一页取出的文字。
    Extracted { want: Want, page: Result<kb_domain::extract::Page, String> },
}

type Wake = Box<dyn Fn() + Send>;

enum Msg {
    Join(usize, Sender<Reply>, Wake),
    Open(usize, Book),
    Want(usize, Vec<Want>),
    Crop { client: usize, token: u64, book: Book, page: u32, rect: [f32; 4], side: u32 },
    Search { client: usize, token: u64, book: Book, query: String },
    Leave(usize),
}

/// 文档线程的把手：只用来发客户端。
pub struct Reader {
    tx: Sender<Msg>,
    next: usize,
}

impl Reader {
    /// 起文档线程。`dll_dir`：pdfium.dll 所在的文件夹（发布版就是程序旁边）。绑不上时线程照常活着，每件活都回那个错。
    pub fn start(dll_dir: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new().name("kb-reader".into()).spawn(move || run(&dll_dir, rx)).expect("起文档线程");
        Self { tx, next: 0 }
    }

    /// 一个客户端和它的回信。`wake`：回信寄出后在文档线程上调用（界面拿它叫窗口重画一帧）。
    pub fn client(&mut self, wake: impl Fn() + Send + 'static) -> (Client, Receiver<Reply>) {
        let (reply, replies) = mpsc::channel();
        let id = self.next;
        self.next += 1;
        let client = Client { id, tx: self.tx.clone() };
        client.send(Msg::Join(id, reply, Box::new(wake)));
        (client, replies)
    }
}

pub struct Client {
    id: usize,
    tx: Sender<Msg>,
}

impl Client {
    /// 打开一本书，回 `Reply::Opened`（每页尺寸）。
    pub fn open(&self, book: Book) {
        self.send(Msg::Open(self.id, book));
    }

    /// 交上"现在还缺的全部活"，整个换掉这个客户端上次交的、还没做的那些（已经滚出视野的页就此丢掉）。
    pub fn want(&self, list: Vec<Want>) {
        self.send(Msg::Want(self.id, list));
    }

    /// 裁剪渲染一页 PDF 的指定矩形区域，不被 `want` 替换，完成后回 `Reply::Cropped`。
    pub fn crop(&self, token: u64, book: Book, page: u32, rect: [f32; 4], side: u32) {
        self.send(Msg::Crop { client: self.id, token, book, page, rect, side });
    }

    /// 在整本 PDF 里搜索关键词，完成后回 `Reply::Searched`。
    pub fn search(&self, token: u64, book: Book, query: String) {
        self.send(Msg::Search { client: self.id, token, book, query });
    }

    /// 发不出去只会是文档线程 panic 没了：回信不再来，页面停在空纸，不拖垮调用方。
    fn send(&self, m: Msg) {
        self.tx.send(m).ok();
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.send(Msg::Leave(self.id));
    }
}

fn run(dll_dir: &std::path::Path, rx: Receiver<Msg>) {
    let pdfium = pdf::bind(dll_dir);
    let mut docs = pdfium.as_ref().map(pdf::Docs::new).map_err(String::clone);
    // 图片 OCR 不靠 PDFium：dll 没绑上照样认；EPUB 也完全不依赖 PDFium
    let mut ocr = extract::Ocr::default();
    let mut epubs: EpubCache = HashMap::new();
    let mut routes: HashMap<usize, (Sender<Reply>, Wake)> = HashMap::new();
    let mut queue = Queue::default();
    loop {
        // 没活就睡到下一封信；有活时先把信箱收空（新的视野换掉旧的），再挑最急的一件
        let first = if queue.is_empty() {
            match rx.recv() {
                Ok(m) => Some(m),
                Err(_) => return,
            }
        } else {
            None
        };
        let mut urgent: Vec<Msg> = Vec::new();
        for m in first.into_iter().chain(rx.try_iter()) {
            match m {
                Msg::Join(c, tx, wake) => drop(routes.insert(c, (tx, wake))),
                Msg::Open(c, book) => queue.open(c, book),
                Msg::Want(c, list) => queue.want(c, list),
                Msg::Crop { .. } | Msg::Search { .. } => urgent.push(m),
                Msg::Leave(c) => {
                    routes.remove(&c);
                    queue.leave(c);
                }
            }
        }
        // 截图与书内搜索属于用户即时交互，优先立刻响应，不排在预取队列后面。
        for u in urgent {
            let (client, reply) = match u {
                Msg::Crop { client, token, book, page, rect, side } => {
                    let png = if is_epub(&book) { Err("EPUB 不支持区域截图".into()) } else { with(&mut docs, |d| d.crop(&book, page, rect, side)) };
                    (client, Reply::Cropped { token, png })
                }
                Msg::Search { client, token, book, query } => {
                    let hits = if is_epub(&book) { Err("EPUB 请在章内搜索".into()) } else { with(&mut docs, |d| d.search(&book, &query)) };
                    (client, Reply::Searched { token, query, hits })
                }
                _ => continue,
            };
            if let Some((tx, wake)) = routes.get(&client)
                && tx.send(reply).is_ok()
            {
                wake();
            }
        }
        let Some(task) = queue.pop() else { continue };
        let (client, reply) = match task {
            Task::Open(c, book) => {
                if is_epub(&book) {
                    let doc = open_epub(&mut epubs, &book, true).map(|(d, _)| d.clone());
                    (c, Reply::Epub { book, doc })
                } else {
                    let sizes = with(&mut docs, |d| d.sizes(&book));
                    let outline = if sizes.is_ok() { docs.as_mut().map_or_else(|_| Vec::new(), |d| d.outline(&book)) } else { Vec::new() };
                    (c, Reply::Opened { sizes, outline, book })
                }
            }
            Task::Do(c, want) => match want.job {
                Job::Render { side, tile } => {
                    let image = if is_epub(&want.book) {
                        let _ = tile;
                        render_epub_cover(&mut epubs, &want.book, want.page, side)
                    } else {
                        with(&mut docs, |d| d.render(&want.book, want.page, side, tile))
                    };
                    (c, Reply::Page { image, want })
                }
                Job::Text => {
                    let layer = if is_epub(&want.book) {
                        Err("EPUB 没有 PDF 逐字层".into())
                    } else {
                        with(&mut docs, |d| d.text(&want.book, want.page))
                    };
                    (c, Reply::Text { layer, want })
                }
                Job::Hash => (c, Reply::Hashed { file: extract::hash(&want.book), want }),
                Job::Pages => (c, Reply::Counted { pages: extract::pages(&mut extract::Ctx { docs: &mut docs, ocr: &mut ocr, epubs: &mut epubs }, &want.book), want }),
                Job::Extract(s) => (c, Reply::Extracted { page: extract::page(&mut extract::Ctx { docs: &mut docs, ocr: &mut ocr, epubs: &mut epubs }, &want.book, want.page, &s), want }),
            },
        };
        if let Some((tx, wake)) = routes.get(&client)
            && tx.send(reply).is_ok()
        {
            wake();
        }
    }
}

fn is_epub(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("epub"))
}

pub(crate) fn open_epub<'e>(epubs: &'e mut EpubCache, book: &Book, refresh: bool) -> Result<&'e (Arc<EpubBook>, Option<Vec<u8>>), String> {
    if refresh || !epubs.contains_key(book) {
        match epub::open(book) {
            Ok((doc, cover)) => {
                epubs.insert(book.clone(), (Arc::new(doc), cover));
            }
            Err(e) => {
                epubs.remove(book);
                return Err(e);
            }
        }
    }
    Ok(&epubs[book])
}

fn render_epub_cover(epubs: &mut EpubCache, book: &Book, page: u32, side: u32) -> Result<Bitmap, String> {
    if page != 0 {
        return Err("EPUB 只支持第 0 页封面渲染".into());
    }
    let (_, cover) = open_epub(epubs, book, false)?;
    let Some(bytes) = cover.as_deref() else {
        return Err("这本 EPUB 没有内嵌封面".into());
    };
    let img = image::load_from_memory(bytes).map_err(|e| format!("EPUB 封面解不开：{e}"))?;
    let target = side.max(1);
    let orig_max = img.width().max(img.height());
    let img = if orig_max > target { img.resize(target, target, FilterType::Lanczos3) } else { img };
    let rgba = img.into_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(Bitmap { width, height, rgba: rgba.into_raw() })
}

/// dll 绑上了就做，没绑上回绑定时的错。
fn with<T>(docs: &mut Result<pdf::Docs, String>, f: impl FnOnce(&mut pdf::Docs) -> Result<T, String>) -> Result<T, String> {
    match docs {
        Ok(d) => f(d),
        Err(e) => Err(e.clone()),
    }
}

/// 测试共用的一条文档线程：PDFium 一个进程只能绑一次，并行的测试各起一条会互相打架。
#[cfg(test)]
pub(crate) fn test_reader() -> std::sync::MutexGuard<'static, Reader> {
    static READER: std::sync::OnceLock<std::sync::Mutex<Reader>> = std::sync::OnceLock::new();
    let dll = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/pdfium").join(if cfg!(windows) { "bin" } else { "lib" });
    READER.get_or_init(|| std::sync::Mutex::new(Reader::start(dll))).lock().unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Tier, Tile};
    use std::{path::Path, sync::Arc};

    /// 走一遍真的 PDFium（先跑 scripts/fetch-pdfium.ps1；PDFium 全进程不能并发，所以只有这一个测试起文档线程，切块也在里面验）：testdata/zh.pdf 是手写的一页中文、字体不内嵌（STSong-Light）。
    #[test]
    fn opens_renders_and_reads_chinese() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (client, replies) = test_reader().client(|| {});
        let book: Book = Arc::from(root.join("testdata/zh.pdf"));
        client.open(book.clone());
        let Reply::Opened { sizes, .. } = replies.recv().unwrap() else { panic!("先回尺寸") };
        assert_eq!(sizes.unwrap(), vec![[595.0, 842.0]]);
        let want = |job, tier| Want { book: book.clone(), page: 0, job, tier };
        client.want(vec![want(Job::Text, Tier::TextLayer), want(Job::Render { side: 512, tile: Tile::WHOLE }, Tier::Visible)]);
        let Reply::Page { image, .. } = replies.recv().unwrap() else { panic!("看得见的页先于文字层") };
        let image = image.unwrap();
        assert_eq!((image.width.max(image.height), image.rgba.len()), (512, (image.width * image.height * 4) as usize));
        let Reply::Text { layer, .. } = replies.recv().unwrap() else { panic!("文字层") };
        let layer = layer.unwrap();
        assert!(crate::quote(&layer, 0..layer.chars.len()).starts_with("床前明月光，疑是地上霜。\n"));
        tiles_stitch_into_the_whole_page(&client, &replies, &book);
    }

    /// 切块渲染：四块拼起来和同一分辨率的整页几乎逐字节一致（块的偏移、取整、接缝都对）。
    fn tiles_stitch_into_the_whole_page(client: &Client, replies: &Receiver<Reply>, book: &Book) {
        let render = |side, tile| {
            client.want(vec![Want { book: book.clone(), page: 0, job: Job::Render { side, tile }, tier: Tier::Visible }]);
            let Reply::Page { image, .. } = replies.recv().unwrap() else { panic!("页图") };
            image.unwrap()
        };
        let whole = render(1024, Tile::WHOLE);
        let mut got = vec![0u8; whole.rgba.len()];
        for (row, col) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let t = render(512, Tile { k: 2, col, row });
            // 取整后第 1 列 / 行从整页的一半（向下取整）开始
            let (x0, y0) = (col * (whole.width / 2), row * (whole.height / 2));
            for y in 0..t.height {
                let (src, dst) = ((y * t.width * 4) as usize, (((y0 + y) * whole.width + x0) * 4) as usize);
                got[dst..dst + (t.width * 4) as usize].copy_from_slice(&t.rgba[src..src + (t.width * 4) as usize]);
            }
        }
        // 跨缝的字形两边各抗锯齿一次，边缘会差几个灰度（实测约万分之三的字节、只在缝边）；其余必须逐字节一致
        let bad = got.iter().zip(&whole.rgba).filter(|(a, b)| a != b).count();
        assert!(bad * 1000 < got.len(), "拼起来的块和整页差太多：{bad} 个字节");
    }

    #[test]
    fn epub_opens_renders_cover_and_extracts_chapters_on_reader_thread() {
        let dir = std::env::temp_dir().join(format!("kb-reader-thread-epub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let with_cover = dir.join("with_cover.epub");
        let no_cover = dir.join("no_cover.epub");
        epub::write_sample_epub(&with_cover, "空间阅读", "测试作者", Some([40, 120, 200])).unwrap();
        epub::write_sample_epub(&no_cover, "无封面", "测试作者", None).unwrap();

        let (client, replies) = test_reader().client(|| {});
        let book: Book = Arc::from(with_cover.as_path());
        client.open(book.clone());
        let Reply::Epub { book: got_book, doc } = replies.recv().unwrap() else { panic!("应回 Reply::Epub") };
        assert_eq!(got_book, book);
        let doc = doc.unwrap();
        assert_eq!(doc.chapters.len(), 3);
        assert!(doc.has_cover);

        // 第 0 页渲染封面 Bitmap（长边缩放到 256）
        client.want(vec![Want { book: book.clone(), page: 0, job: Job::Render { side: 256, tile: Tile::WHOLE }, tier: Tier::Visible }]);
        let Reply::Page { image, .. } = replies.recv().unwrap() else { panic!("应回封面 Bitmap") };
        let bmp = image.unwrap();
        assert_eq!((bmp.width.max(bmp.height), bmp.rgba.len()), (256, (bmp.width * bmp.height * 4) as usize));

        // 无封面 EPUB 渲染第 0 页返回清晰错误
        let nc_book: Book = Arc::from(no_cover.as_path());
        client.want(vec![Want { book: nc_book.clone(), page: 0, job: Job::Render { side: 256, tile: Tile::WHOLE }, tier: Tier::Visible }]);
        let Reply::Page { image, .. } = replies.recv().unwrap() else { panic!("应回封面失败信息") };
        assert!(image.is_err());

        // Tier::Import 数页 + 逐章抽字
        let settings = extract::Settings { pdf_min_chars: 1, ocr_dpi: 150 };
        client.want(vec![
            Want { book: book.clone(), page: 0, job: Job::Pages, tier: Tier::Import },
            Want { book: book.clone(), page: 0, job: Job::Extract(settings), tier: Tier::Import },
            Want { book: book.clone(), page: 1, job: Job::Extract(settings), tier: Tier::Import },
            Want { book: book.clone(), page: 2, job: Job::Extract(settings), tier: Tier::Import },
        ]);
        let Reply::Counted { pages, .. } = replies.recv().unwrap() else { panic!("应回章数") };
        assert_eq!(pages.unwrap(), 3);

        for idx in 0..3 {
            let Reply::Extracted { want, page } = replies.recv().unwrap() else { panic!("应回第 {idx} 章取字") };
            assert_eq!(want.page, idx);
            let p = page.unwrap();
            assert_eq!(p.engine, "epub");
            assert_eq!(p.text.lines().count(), p.lines.len());
            assert!(!p.text.trim().is_empty());
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
