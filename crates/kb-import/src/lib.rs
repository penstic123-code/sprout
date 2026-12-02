//! 导入（design/inbox.md 第 5 节）：库外的文件、文件夹、Obsidian 库、别的 AI 的对话导出 → 收集盒里的卡；投递口监听。
//!
//! 一条管线：来源 → 附件进 files/（`Store::import_file`）→ 建卡（每 `[import] chunk` 张拼成一个 `batch`，交给调用方执行）
//! → 取文字（`import_file` 放好文件就排进 kb-reader 的队列，见 `Vault::on_import`，这里不管）。
//! kb-import 不认识命令层：建卡的 batch 交给调用方的 `submit`（界面接命令线程，命令行直接调 `Engine::exec`），
//! 所以发起写入的仍只有命令层一处，撤销、操作日志的规矩照旧。
//!
//! 线程：`spawn` 起一条 kb-import 线程跑一次导入（读库外文件、复制附件、拼批次），进度和结果经回调交出；
//! 投递口（`drop_box::watch`）是另一条 kb-import-drop 线程。两条都不碰窗口、不调 `exec`。
//!
//! 导出（`export`，design/export.md）是反方向：快照 → 库外的 Markdown 文件夹和 JSON Canvas，同一套 `Cancel` / `Handle`、
//! 同样形状的 `Event` / `Report`，在自己的 kb-export 线程上跑，只读不写库。

mod chat;
mod drop_box;
pub mod export;
mod links;
mod note;
mod pipeline;
mod provenance;
mod run;
mod scan;
mod settings;
mod tree;
mod twin;

pub use drop_box::{watch, DropBox};
pub use run::{bring, run, spawn, Brought, Cancel, Event, Failure, Handle, Job, Report};
pub use scan::{scan, Counts};
pub use settings::Settings;

/// 按文件名认得出是 Markdown 或文本（拖到白板上时这两种走导入的内容处理）。
pub fn is_text(name: &str) -> bool {
    matches!(tree::Kind::of(name), Some(tree::Kind::Markdown | tree::Kind::Text))
}

/// 执行一批：参数是 `batch` 命令的参数 `{ "commands": [...] }`，第二个是指定的操作 id（投递口用，见 `Ctx::op`）；
/// 返回 `batch` 的结果（含 `op`）。界面接到命令线程上，命令行接到 `Engine::exec("batch", ..)`。
pub trait Submit {
    fn batch(&mut self, args: serde_json::Value, op: Option<String>) -> Result<serde_json::Value, String>;
}

impl<F: FnMut(serde_json::Value, Option<String>) -> Result<serde_json::Value, String>> Submit for F {
    fn batch(&mut self, args: serde_json::Value, op: Option<String>) -> Result<serde_json::Value, String> {
        self(args, op)
    }
}
