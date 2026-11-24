//! 监听 notes/：文件夹里有任何动静就调用 `on_change`。只管"有动静"，
//! 合并突发事件、认出哪些是自己写的，都在写入线程那边做。

use std::path::Path;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};

use crate::err::{fail, Res};

/// 返回的监听器要一直拿着，丢掉就停了。
pub fn start(notes: &Path, on_change: impl Fn() + Send + 'static) -> Res<RecommendedWatcher> {
    let mut w = notify::recommended_watcher(move |_| on_change()).map_err(fail)?;
    w.watch(notes, RecursiveMode::NonRecursive).map_err(fail)?;
    Ok(w)
}
