//! Markdown 读写、SQLite、单一写入线程、操作日志、重建索引（plan.md 2.1）。
//! 对外只露 `Vault`（实现 `kb_domain::Store`）；`Core` 和 `Step` 给测试和崩溃恢复演练用。

mod attach_index;
pub mod backup;
mod board_state;
mod chat_state;
mod core;
mod concept;
mod gist;
mod embedding;
mod err;
mod excerpt_index;
mod extract;
mod feed;
mod filename;
mod files;
mod index;
pub mod md;
mod md_props;
pub mod members;
mod md_relation;
mod maintain;
mod map_state;
mod names;
mod op_log;
pub mod owner;
mod persist;
mod problems;
mod reading;
mod recall_state;
mod recover;
mod schema;
mod settings;
mod short_id;
mod sql_state;
mod updated_index;
mod txn;
mod usage;
mod vault;
mod watch;

pub use core::{db_path, wal_path, Core, Step, DB_REL};
pub use feed::Feed;
pub use kb_domain::MapView;
pub use recover::Recovery;
pub use problems::Problems;
pub use usage::UsageSum;
pub use vault::Vault;
