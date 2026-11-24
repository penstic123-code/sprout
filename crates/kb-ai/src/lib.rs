//! AI 后端（chat-ai.md、extending.md）：模型接入注册表、会话循环、由命令注册表生成的工具定义、`embed`、密钥存取。
//! 只依赖 kb-domain 和 kb-command；存储经 `kb_command::Engine`，不认识 kb-store，也不画界面。
//!
//! 用法：`Settings::load(vault)` -> `providers::make(&settings.ai.provider, &settings)` -> `Chat::new` -> `Chat::start`，
//! 然后读 `TurnHandle::events`（最后一个事件一定是 `Done(Status)`）。

mod event;
mod provider;
pub mod providers;
pub mod secret;
mod session;
mod settings;
mod summary;
mod tools;

pub use event::{SessionEvent, Status};
pub use provider::{ModelError, ModelEvent, ModelProvider, Stop, ToolDef, TurnRequest};
pub use session::{Chat, TurnHandle};
pub use settings::Settings;
pub use tools::EMBED;
