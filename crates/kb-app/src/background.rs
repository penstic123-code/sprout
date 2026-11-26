//! 后台算、界面取：和数据量成正比的活（裁剪缓存重建、聚焦排布）不许落在界面线程上（architecture.md 第 3 节）。
//! 一个 `Latest` 一条线程（第一次用时才起）：只算最新交来的那份，中间被盖掉的直接丢；算好放进 ArcSwap，
//! 界面每帧不等锁地取走。界面换下来的大块旧数据也送回这条线程去释放，免得一万个实例的释放落在某一帧里。

use std::{
    any::Any,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use arc_swap::ArcSwapOption;

type Task<T> = Box<dyn FnOnce() -> T + Send>;
/// 算好、放进 ArcSwap 之后调（在后台线程上）：叫界面醒来取。
type Wake = Box<dyn FnOnce() + Send>;

enum Msg<T> {
    Run(Task<T>, Option<Wake>),
    Drop(Box<dyn Any + Send>),
}

pub struct Latest<T> {
    tx: Option<Sender<Msg<T>>>,
    done: Arc<ArcSwapOption<T>>,
}

impl<T> Default for Latest<T> {
    fn default() -> Self {
        Latest { tx: None, done: Arc::new(ArcSwapOption::empty()) }
    }
}

impl<T: Send + Sync + 'static> Latest<T> {
    /// 交一份活；前面还没开始算的被它盖掉。
    pub fn submit(&mut self, task: impl FnOnce() -> T + Send + 'static) {
        self.send(Msg::Run(Box::new(task), None));
    }

    /// 同 `submit`，算好并放好之后调 wake（先放好再叫，界面醒来时一定取得到）。
    pub fn submit_waking(&mut self, task: impl FnOnce() -> T + Send + 'static, wake: impl FnOnce() + Send + 'static) {
        self.send(Msg::Run(Box::new(task), Some(Box::new(wake))));
    }

    /// 算好的最新一份（取走；没有新的就是 None）。
    pub fn take(&self) -> Option<Arc<T>> {
        self.done.swap(None)
    }

    /// 让后台线程去释放它。
    pub fn discard(&mut self, junk: impl Any + Send) {
        self.send(Msg::Drop(Box::new(junk)));
    }

    fn send(&mut self, msg: Msg<T>) {
        let done = self.done.clone();
        let tx = self.tx.get_or_insert_with(|| {
            let (tx, rx) = mpsc::channel();
            thread::Builder::new().name("kb-background".into()).spawn(move || work(rx, done)).expect("起后台线程");
            tx
        });
        // 线程只在通道关掉时退出，送不出去说明它崩了：那份活就算了，界面照旧画旧的。
        let _ = tx.send(msg);
    }
}

/// `Latest` 加"这份活是给哪个状态算的"：交活时带上 key，取回时只收 key 等于现在要的那份，别的丢掉
/// （算的途中状态又变了：换空间、换中心、换快照）。聚焦和树状图共用。
pub struct Keyed<K, T> {
    work: Latest<(K, T)>,
    /// 最近一次交出去、还没取回的 key；取回的正是它才算完（途中被换下的旧活取回时，新的还在算）。
    asked: Option<K>,
}

impl<K, T> Default for Keyed<K, T> {
    fn default() -> Self {
        Keyed { work: Latest::default(), asked: None }
    }
}

impl<K: PartialEq + Clone + Send + Sync + 'static, T: Clone + Send + Sync + 'static> Keyed<K, T> {
    pub fn submit(&mut self, key: K, task: impl FnOnce() -> T + Send + 'static) {
        self.asked = Some(key.clone());
        self.work.submit(move || (key, task()));
    }

    /// 同 `submit`，算好后叫界面醒来。
    pub fn submit_waking(&mut self, key: K, task: impl FnOnce() -> T + Send + 'static, wake: impl FnOnce() + Send + 'static) {
        self.asked = Some(key.clone());
        self.work.submit_waking(move || (key, task()), wake);
    }

    /// 取回算好的最新一份；不是给 `want` 算的就丢掉。
    pub fn take(&mut self, want: &K) -> Option<T> {
        let (key, done) = Arc::unwrap_or_clone(self.work.take()?);
        if self.asked.as_ref() == Some(&key) {
            self.asked = None;
        }
        (key == *want).then_some(done)
    }

    /// 交了还没取回（界面据此继续画，结果到了那帧换上）。
    pub fn busy(&self) -> bool {
        self.asked.is_some()
    }
}

fn work<T>(rx: Receiver<Msg<T>>, done: Arc<ArcSwapOption<T>>) {
    while let Ok(first) = rx.recv() {
        // 把排着的都收下来：释放的照做，要算的只留最后一份。
        let mut task = None;
        for msg in std::iter::once(first).chain(rx.try_iter()) {
            match msg {
                Msg::Run(t, w) => task = Some((t, w)),
                Msg::Drop(junk) => drop(junk),
            }
        }
        if let Some((t, wake)) = task {
            // 换下来的上一份（界面没取走的）也在这里释放。
            drop(done.swap(Some(Arc::new(t()))));
            if let Some(wake) = wake {
                wake();
            }
        }
    }
}
