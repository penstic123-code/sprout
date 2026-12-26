//! 取文字的排队和收结果（design/inbox.md 5.5、5.7）：一个 `Client`，只交 `Tier::Import` 的活，所以随时给阅读页让路。
//! 交来的文件一份一份走：`Job::Hash`（内容哈希 + 戳）→ 存储里已有这份内容（`known`）就只交名字，
//! 否则 `Job::Pages` 数页、一页页排 `Job::Extract`，整份取完交给 `done` 一次（kb-app 接成 `Store::put_extract`）。
//! 一次只交一件活：回信对上队首就前进，所以排一千份文件也不会每封回信都重交一千件。
//! 没有自己的线程：回信到了，文档线程调客户端的 wake，就在那里收信、排下一件（几微秒的账，加上 `known` 一次只读查询）。
//! 一份文件中途出错（读不了、PDF 坏了、pdfium.dll 没绑上）整份放弃，不写半份；下次打开时的补取会再排它。

use std::{
    collections::{HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{mpsc::Receiver, Arc, Mutex, Weak},
};

use kb_domain::extract::{FileStamp, Page};

use super::Settings;
use crate::{Book, Client, Job, Reader, Reply, Tier, Want};

type Known = Box<dyn Fn(u64) -> bool + Send>;
type Done = Box<dyn Fn(&Path, FileStamp, u64, Option<Vec<Page>>) + Send>;

/// 取文字的客户端。克隆的是同一个队列；全部丢掉就不再取（还没做的活随客户端离开队列）。
#[derive(Clone)]
pub struct Extractor {
    state: Arc<Mutex<Option<State>>>,
}

struct State {
    client: Client,
    replies: Receiver<Reply>,
    known: Known,
    done: Done,
    settings: Settings,
    /// 还没算哈希的文件，先来先做；`queued` 是同一批文件，排重用。
    todo: VecDeque<Book>,
    queued: HashSet<Book>,
    /// 正在取的那份。
    current: Option<Current>,
}

struct Current {
    book: Book,
    stamp: FileStamp,
    hash: u64,
    /// 各页（None = 还没取到）；整个是 None = 还没数页。
    pages: Option<Vec<Option<Page>>>,
}

impl Extractor {
    /// `known(hash)`：存储里有没有这份内容；`done(文件, 戳, 哈希, 各页)`：一份文件好了，各页是 None = 这份内容早取过、只记名字。
    /// 两个都在文档线程上调，不能等久。
    pub fn start(
        reader: &mut Reader,
        settings: Settings,
        known: impl Fn(u64) -> bool + Send + 'static,
        done: impl Fn(&Path, FileStamp, u64, Option<Vec<Page>>) + Send + 'static,
    ) -> Extractor {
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
        let s = State { client, replies, known: Box::new(known), done: Box::new(done), settings, todo: VecDeque::new(), queued: HashSet::new(), current: None };
        *state.lock().expect("取文字状态") = Some(s);
        Extractor { state }
    }

    /// 一次排上一批文件（不认识的格式不收；已排着的不重复排）。任何线程都能调，立刻返回。
    pub fn add_all(&self, paths: impl IntoIterator<Item = PathBuf>) {
        let mut guard = self.state.lock().expect("取文字状态");
        let s = guard.as_mut().expect("start 里已装好");
        let idle = s.current.is_none() && s.todo.is_empty();
        for path in paths.into_iter().filter(|p| super::supported(p)) {
            let book: Book = Arc::from(path);
            if s.current.as_ref().is_some_and(|c| c.book == book) || !s.queued.insert(book.clone()) {
                continue;
            }
            s.todo.push_back(book);
        }
        // 已经在忙就不用重交：手上那件做完时自然轮到新排的
        if idle {
            s.submit();
        }
    }

    /// 排上一个文件。
    pub fn add(&self, path: &Path) {
        self.add_all([path.to_path_buf()]);
    }
}

impl State {
    /// 收下全部回信，再交下一件活。回信都按书和页对账，对不上的（旧单子上的）直接丢掉。
    fn pump(&mut self) {
        while let Ok(reply) = self.replies.try_recv() {
            match reply {
                Reply::Hashed { want, file } => {
                    if self.current.is_some() || self.todo.front() != Some(&want.book) {
                        continue;
                    }
                    let book = self.todo.pop_front().expect("刚对上队首");
                    self.queued.remove(&book);
                    match file {
                        Ok((hash, stamp)) if (self.known)(hash) => (self.done)(&book, stamp, hash, None),
                        Ok((hash, stamp)) => self.current = Some(Current { book, stamp, hash, pages: None }),
                        Err(e) => eprintln!("取文字：{} 读不了：{e}", book.display()),
                    }
                }
                Reply::Counted { want, pages } => {
                    let Some(c) = self.current.as_mut().filter(|c| c.pages.is_none() && c.book == want.book) else { continue };
                    match pages {
                        // 没有页的文件也记下：整份是空的，不在每次打开时重试
                        Ok(0) => {
                            let c = self.current.take().expect("刚取到");
                            (self.done)(&c.book, c.stamp, c.hash, Some(Vec::new()));
                        }
                        Ok(n) => c.pages = Some(vec![None; n as usize]),
                        Err(e) => {
                            eprintln!("取文字：{} 数不了页：{e}", c.book.display());
                            self.current = None;
                        }
                    }
                }
                Reply::Extracted { want, page } => {
                    let Some(c) = self.current.as_mut().filter(|c| c.book == want.book) else { continue };
                    let Some(slot) = c.pages.as_mut().and_then(|p| p.get_mut(want.page as usize)).filter(|p| p.is_none()) else { continue };
                    match page {
                        Ok(p) => *slot = Some(p),
                        Err(e) => {
                            eprintln!("取文字：{} 第 {} 页失败：{e}", c.book.display(), want.page + 1);
                            self.current = None;
                            continue;
                        }
                    }
                    if c.pages.as_ref().is_some_and(|p| p.iter().all(Option::is_some)) {
                        let c = self.current.take().expect("刚取到");
                        let pages = c.pages.expect("刚看过").into_iter().flatten().collect();
                        (self.done)(&c.book, c.stamp, c.hash, Some(pages));
                    }
                }
                Reply::Opened { .. } | Reply::Epub { .. } | Reply::Page { .. } | Reply::Text { .. } | Reply::Cropped { .. } | Reply::Searched { .. } => {}
            }
        }
        self.submit();
    }

    /// 正在取的那份：没数页就数页，否则交还缺的页；没有在取的就算队首那份的哈希。
    fn submit(&self) {
        let want = |book: &Book, page, job| Want { book: book.clone(), page, job, tier: Tier::Import };
        let list = match &self.current {
            Some(Current { book, pages: None, .. }) => vec![want(book, 0, Job::Pages)],
            Some(Current { book, pages: Some(pages), .. }) => {
                let job = Job::Extract(self.settings);
                pages.iter().enumerate().filter(|(_, p)| p.is_none()).map(|(i, _)| want(book, i as u32, job)).collect()
            }
            None => self.todo.front().map(|b| want(b, 0, Job::Hash)).into_iter().collect(),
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
        let ex = Extractor::start(&mut crate::thread::test_reader(), settings, move |h| *seen.lock().unwrap() == Some(h), move |_, _, h, pages| {
            *mark.lock().unwrap() = Some(h);
            tx.send(pages).unwrap();
        });
        let pdf = root.join("testdata/zh.pdf");
        ex.add(&pdf);
        let mut pages = rx.recv_timeout(Duration::from_secs(30)).expect("取完一份").expect("第一次要取字");
        ex.add(&pdf);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).expect("已有的只记名字"), None, "已有的不再取");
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
