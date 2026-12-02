//! 软件的数据根目录（默认知识库、本地模型、崩溃日志都放在它下面的 `knowledge-engine/`）。
//! 各系统的标准位置只在这里写一次：Windows `%APPDATA%`，macOS `~/Library/Application Support`，别的类 Unix `~/.local/share`。

use std::path::PathBuf;

pub fn app_data_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        Some(if cfg!(target_os = "macos") { home.join("Library").join("Application Support") } else { home.join(".local").join("share") })
    }
}
