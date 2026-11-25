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

enum Msg<T> {
    Run(Task<T>),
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
        self.send(Msg::Run(Box::new(task)));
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

fn work<T>(rx: Receiver<Msg<T>>, done: Arc<ArcSwapOption<T>>) {
    while let Ok(first) = rx.recv() {
        // 把排着的都收下来：释放的照做，要算的只留最后一份。
        let mut task = None;
        for msg in std::iter::once(first).chain(rx.try_iter()) {
            match msg {
                Msg::Run(t) => task = Some(t),
                Msg::Drop(junk) => drop(junk),
            }
        }
        if let Some(t) = task {
            // 换下来的上一份（界面没取走的）也在这里释放。
            drop(done.swap(Some(Arc::new(t()))));
        }
    }
}
