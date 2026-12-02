//! 全局崩溃日志：在程序入口注册 panic hook，崩溃时将时间、版本、线程、panic 信息、源码位置与完整调用栈
//! 写入知识库目录下的 `.kb/logs/crash-<timestamp>.log`（以及本机应用数据目录 `logs/crash-<timestamp>.log`），同时保留默认标准错误输出。

use std::{
    backtrace::Backtrace,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

/// 崩溃日志里 panic 消息最多留这么多字符：消息里可能夹着用户内容（文件名、笔记片段），日志只要够定位。
const MAX_MSG_CHARS: usize = 200;

static VAULT: Mutex<Option<PathBuf>> = Mutex::new(None);

/// 记录当前打开的知识库目录：崩溃时优先往 `<vault>/.kb/logs/crash-<timestamp>.log` 写一份。
pub fn set_vault(dir: PathBuf) {
    if let Ok(mut slot) = VAULT.lock() {
        *slot = Some(dir);
    }
}

/// 安装全局 panic hook（在 `main` 最前面调一次）。
pub fn install() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let report = format_report(info);
        for path in log_paths(&stamp) {
            let _ = append(&path, &report);
        }
        prev(info);
    }));
}

fn format_report(info: &std::panic::PanicHookInfo<'_>) -> String {
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f %:z");
    let thread = std::thread::current();
    let thread_name = thread.name().unwrap_or("<unnamed>");
    let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic payload>".to_string()
    };
    let msg: String = if msg.chars().count() > MAX_MSG_CHARS { msg.chars().take(MAX_MSG_CHARS).chain("…".chars()).collect() } else { msg };
    let loc = info.location().map_or_else(|| "<unknown>".to_string(), |l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
    let vault = VAULT.lock().ok().and_then(|v| v.clone()).and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "<none>".to_string());
    let bt = Backtrace::force_capture();
    format!(
        "========================================\n\
         time: {now}\n\
         version: {} ({}/{})\n\
         thread: {thread_name}\n\
         vault: {vault}\n\
         location: {loc}\n\
         message: {msg}\n\
         backtrace:\n{bt}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}

fn log_paths(stamp: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let name = format!("crash-{stamp}.log");
    if let Ok(slot) = VAULT.lock()
        && let Some(dir) = slot.as_ref()
    {
        out.push(dir.join(".kb").join("logs").join(&name));
    }
    // 崩溃日志留在 %LOCALAPPDATA%（本机、不漫游）：挪到 app_dir 会和已有的日志分家；取不到才退到统一的 app_dir。
    let logs = std::env::var_os("LOCALAPPDATA").map(|b| PathBuf::from(b).join(kb_domain::paths::APP_DIR)).or_else(kb_domain::paths::app_dir);
    if let Some(base) = logs {
        let p = base.join("logs").join(&name);
        if !out.contains(&p) {
            out.push(p);
        }
    } else if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let p = dir.join(&name);
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

fn append(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    f.write_all(text.as_bytes())?;
    f.flush()
}
