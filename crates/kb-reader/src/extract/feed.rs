//! 取文字的排队和收结果（design/inbox.md 5.5、5.7）：一个 `Client`，只交 `Tier::Import` 的活，所以随时给阅读页让路。
//! 交来的文件先排 `Job::Hash`（内容哈希 + 页数）；存储里已有这份（`known`）就跳过，否则一页页排 `Job::Extract`，
//! 整份取完交给 `done` 一次（kb-app 接成 `Store::put_extract`）。同一时间只取一份文件，取完再看下一份。
//! 没有自己的线程：回信到了，文档线程调客户端的 wake，就在那里收信、排下一件（几微秒的账，加上 `known` 一次只读查询）。
//! 一份文件中途出错（读不了、PDF 坏了、pdfium.dll 没绑上）整份放弃，不写半份；下次打开时的补取会再排它。

use std::{
    collections::VecDeque,
    path::Path,
    sync::{mpsc::Receiver, Arc, Mutex, Weak},
};

use kb_domain::extract::Page;

use super::Settings;
use crate::{Book, Client, Job, Reader, Reply, Tier, Want};

type Known = Box<dyn Fn(u64) -> bool + Send>;
type Done = Box<dyn Fn(u64, Vec<Page>) + Send>;

/// 取文字的客户端。丢掉它就不再取（还没做的活随客户端离开队列）。
pub struct Extractor {
    state: Arc<Mutex<Option<State>>>,
}

struct State {
    client: Client,
    replies: Receiver<Reply>,
    known: Known,
    done: Done,
    settings: Settings,
    /// 还没算哈希的文件，先来先做。
    todo: VecDeque<Book>,
    /// 正在取的那份：文件、哈希、各页（None = 还没取到）。
    current: Option<(Book, u64, Vec<Option<Page>>)>,
}

impl Extractor {
    /// `known(hash)`：存储里有没有这份；`done(hash, pages)`：一份取完了。两个都在文档线程上调，不能等久。
    pub fn start(reader: &mut Reader, settings: Settings, known: impl Fn(u64) -> bool + Send + 'static, done: impl Fn(u64, Vec<Page>) + Send + 'static) -> Extractor {
        let state = Arc::new(Mutex::new(None));
        // wake 只拿弱引用：文档线程的路由表握着 wake，强引用会让客户端永远不离开、文档线程永远不退出
        let weak: Weak<Mutex<Option<State>>> = Arc::downgrade(&state);
        let (client, replies) = reader.client(move || {
            if let Some(s) = weak.upgrade()
                && let Some(s) = s.lock().expect("取文字状态").as_mut()
            {
                s.pump();
            }
        });
        *state.lock().expect("取文字状态") = Some(State { client, replies, known: Box::new(known), done: Box::new(done), settings, todo: VecDeque::new(), current: None });
        Extractor { state }
    }

    /// 排上一个文件（不认识的格式不收；已排着的不重复排）。任何线程都能调，立刻返回。
    pub fn add(&self, path: &Path) {
        if !super::supported(path) {
            return;
        }
        let mut guard = self.state.lock().expect("取文字状态");
        let s = guard.as_mut().expect("start 里已装好");
        let book: Book = Arc::from(path);
        if s.todo.contains(&book) || s.current.as_ref().is_some_and(|(b, ..)| *b == book) {
            return;
        }
        s.todo.push_back(book);
        s.submit();
    }
}

impl State {
    /// 收下全部回信，再把"现在还缺的活"整份交上去。
    /// 回信都按书和页对账，对不上的（交上去的新单子里又有一件已经在做的，做了两遍）直接丢掉。
    fn pump(&mut self) {
        while let Ok(reply) = self.replies.try_recv() {
            match reply {
                Reply::Hashed { want, file } => {
                    // 正在取一份时来的哈希是旧单子上的，那个文件留在 todo 里，轮到时再算
                    if self.current.is_some() {
                        continue;
                    }
                    let Some(i) = self.todo.iter().position(|b| *b == want.book) else { continue };
                    let book = self.todo.remove(i).expect("刚找到");
                    match file {
                        Ok((hash, pages)) if pages > 0 && !(self.known)(hash) => self.current = Some((book, hash, vec![None; pages as usize])),
                        Ok(_) => {}
                        Err(e) => eprintln!("取文字：{} 读不了：{e}", book.display()),
                    }
                }
                Reply::Extracted { want, page } => {
                    let Some((book, hash, pages)) = self.current.as_mut() else { continue };
                    let Some(slot) = pages.get_mut(want.page as usize).filter(|p| p.is_none() && *book == want.book) else { continue };
                    match page {
                        Ok(p) => *slot = Some(p),
                        Err(e) => {
                            eprintln!("取文字：{} 第 {} 页失败：{e}", book.display(), want.page + 1);
                            self.current = None;
                            continue;
                        }
                    }
                    if pages.iter().all(Option::is_some) {
                        let hash = *hash;
                        let pages = std::mem::take(pages).into_iter().flatten().collect();
                        self.current = None;
                        (self.done)(hash, pages);
                    }
                }
                Reply::Opened { .. } | Reply::Page { .. } | Reply::Text { .. } => {}
            }
        }
        self.submit();
    }

    /// 正在取的那份还缺的页；没有在取的就排全部待算哈希的文件。
    fn submit(&self) {
        let want = |book: &Book, page, job| Want { book: book.clone(), page, job, tier: Tier::Import };
        let list = match &self.current {
            Some((book, _, pages)) => {
                let job = Job::Extract(self.settings);
                pages.iter().enumerate().filter(|(_, p)| p.is_none()).map(|(i, _)| want(book, i as u32, job)).collect()
            }
            None => self.todo.iter().map(|b| want(b, 0, Job::Hash)).collect(),
        };
        self.client.want(list);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    /// 排一份文件、等它交出来；`known` 只认第一次交出来的哈希，第二次排同一份就跳过、不再交。
    fn extract(settings: Settings) -> Page {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (tx, rx) = mpsc::channel();
        let seen = Arc::new(Mutex::new(None));
        let mark = seen.clone();
        let ex = Extractor::start(&mut crate::thread::test_reader(), settings, move |h| *seen.lock().unwrap() == Some(h), move |h, pages| {
            *mark.lock().unwrap() = Some(h);
            tx.send(pages).unwrap();
        });
        let pdf = root.join("testdata/zh.pdf");
        ex.add(&pdf);
        let mut pages = rx.recv_timeout(Duration::from_secs(30)).expect("取完一份");
        ex.add(&pdf);
        assert!(rx.recv_timeout(Duration::from_secs(2)).is_err(), "已有的不再取");
        assert_eq!(pages.len(), 1);
        let page = pages.remove(0);
        assert_eq!(page.text.lines().count(), page.lines.len());
        page
    }

    /// 走真的 PDFium（先跑 scripts/fetch-pdfium.ps1）：文字层够多，不做 OCR。
    #[test]
    fn extracts_pdf_text_once() {
        let page = extract(Settings { pdf_min_chars: 1, ocr_dpi: 150 });
        assert_eq!(page.engine, "pdfium");
        assert!(page.text.starts_with("床前明月光，疑是地上霜。\n"));
    }

    /// 当成扫描页：PDFium 画成位图交给 Windows OCR，要这台电脑装了中文识别组件。
    #[test]
    #[ignore]
    fn ocr_scanned_page() {
        let page = extract(Settings { pdf_min_chars: u32::MAX, ocr_dpi: 150 });
        assert!(page.engine.starts_with("ocr:zh"), "{}", page.engine);
        assert!(page.text.contains("明月"), "{}", page.text);
    }
}
