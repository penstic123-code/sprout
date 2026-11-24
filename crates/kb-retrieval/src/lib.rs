//! 检索（P6b，design/retrieval.md）：本地向量 + 全文，RRF 合并。
//! 接线：`kb_retrieval::attach(vault.clone(), 文件夹)`（唯一入口）。
//! 之后命令层的 `search` 自动走混合检索；模型没下载好之前自动只用全文。

mod blocks;
mod download;
mod embedder;
mod embedders;
mod flat;
mod fusion;
mod hybrid;
mod nearest;
mod registry;
mod settings;
mod sync;
mod tokens;
mod worker;

pub use embedder::Embedder;
pub use hybrid::Retrieval;
pub use settings::Settings;
pub use worker::attach;
