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

/// 软件自己的文件夹名；各处都从 `app_dir()` 取，不再各自拼。
pub const APP_DIR: &str = "knowledge-engine";

/// `<数据根>/knowledge-engine`：状态记录、检索模型、默认库、日志的家。
pub fn app_dir() -> Option<PathBuf> {
    app_data_dir().map(|d| d.join(APP_DIR))
}
