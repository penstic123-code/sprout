//! 监听 notes/：把动静报给 `on_change`。只管报，合并突发事件、认出哪些是自己写的，都在写入线程那边做。
//! 报的是事件里的路径；`None` = 系统说事件丢了（缓冲溢出）或监听出错，调用方要全扫。

use std::path::{Path, PathBuf};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::err::{fail, Res};

/// 返回的监听器要一直拿着，丢掉就停了。
pub fn start(notes: &Path, on_change: impl Fn(Option<Vec<PathBuf>>) + Send + 'static) -> Res<RecommendedWatcher> {
    let mut w = notify::recommended_watcher(move |e: notify::Result<notify::Event>| {
        on_change(e.ok().filter(|e| !e.need_rescan()).map(|e| e.paths));
    })
    .map_err(fail)?;
    w.watch(notes, RecursiveMode::NonRecursive).map_err(fail)?;
    Ok(w)
}
