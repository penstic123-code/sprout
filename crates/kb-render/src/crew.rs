//! 帮忙排字的一组线程（全程序一组，线程名 kb-type-N）：一帧里一下冒出很多段新字（跳到新位置、放大进框的第一帧，一两百段），
//! 一段段排版、拼行要七八毫秒；text.rs `prepare` 把它们分给这组线程一起做，这一帧照样画全，不拖到下一帧冒出来。
//! 每个线程一个排版器，都从同一个 fork 出来（kb-text `Typesetter::fork`）：字体库只扫一次，字体数据是同一份，
//! 各线程和界面线程取的字形在缓存里认得出是同一个（glyphs.rs 按字体数据认字体）。
//! 只做纯 CPU 的排版和取字形轮廓，不碰 GPU、不碰缓存：结果交回界面线程，由它放进缓存。

use std::sync::{Mutex, MutexGuard, OnceLock};

use kb_text::Typesetter;
use rayon::{ThreadPool, ThreadPoolBuilder};

pub struct Crew {
    pool: ThreadPool,
    /// 第 i 个线程用第 i 个。各用各的，从不争；放在 Mutex 里只是为了能交给几个线程共享。
    sets: Vec<Mutex<Typesetter>>,
}

/// 全程序一组：窗口、截图、设置页的小桌面各有一个渲染器，线程不跟着翻倍。第一次要时才起（第一个渲染器建起来时）。
pub fn crew() -> &'static Crew {
    static CREW: OnceLock<Crew> = OnceLock::new();
    CREW.get_or_init(|| {
        // 一半的逻辑核：一两百段新字分下去每个线程只剩一两毫秒；另一半留给后台重建和别的程序。
        let n = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1));
        let pool = ThreadPoolBuilder::new().num_threads(n).thread_name(|i| format!("kb-type-{i}")).start_handler(|_| crate::urgent()).build().expect("起排字线程");
        let mut base = Typesetter::default();
        Crew { pool, sets: (0..n).map(|_| Mutex::new(base.fork())).collect() }
    })
}

impl Crew {
    /// 在这组线程上跑 `f`（里面用 rayon 的并行迭代分活），做完才返回。
    pub fn run<R: Send>(&self, f: impl FnOnce() -> R + Send) -> R {
        self.pool.install(f)
    }

    /// 当前这个帮忙线程的排版器（只在 `run` 里面调）。
    pub fn set(&self) -> MutexGuard<'_, Typesetter> {
        let i = rayon::current_thread_index().expect("只在排字线程上取排版器");
        self.sets[i].lock().unwrap_or_else(|e| e.into_inner())
    }
}
