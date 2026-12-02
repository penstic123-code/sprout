//! 在资源管理器（macOS 是访达）里打开一个文件夹：设置页的导出、知识库两处用。

use std::path::Path;

/// 在资源管理器（macOS 是访达）里打开文件夹（不等它，开不了就写日志：界面没有错误位置）。
pub fn open_folder(dir: &Path) {
    // opener 在 macOS / Windows / Linux 各用各的文件管理器；它会等子进程，所以放后台线程。
    let dir = dir.to_path_buf();
    std::thread::spawn(move || {
        if let Err(e) = opener::open(&dir) {
            eprintln!("打不开文件夹 {}：{e}", dir.display());
        }
    });
}
