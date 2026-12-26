//! AI 后端（chat-ai.md、extending.md）：模型接入注册表、会话循环、由命令注册表生成的工具定义、`embed`、密钥存取。
//! 只依赖 kb-domain 和 kb-command；存储经 `kb_command::Engine`，不认识 kb-store，也不画界面。
//!
//! 用法：`Settings::load(Some(vault))` -> `providers::claude(&settings, Task::Chat)`（命令行的 `--fake` 和测试用 `providers::make("fake", ..)`）-> `Chat::new` -> `Chat::start`，
//! 然后读 `TurnHandle::events`（最后一个事件一定是 `Done(Status)`）。

mod board_context;
mod claude_code;
mod codex;
mod gemini_cli;
mod compact;
mod connect;
mod demo_step;
mod event;
pub mod instant_suggest;
mod local;
mod organize;
mod organize_agenda;
mod organize_ask;
mod organize_concepts;
mod organize_hidden;
mod organize_progress;
mod organize_waiting;
mod organize_due;
mod picks;
mod pivot_map;
mod provider;
pub mod providers;
pub mod secret;
mod session;
mod settings;
mod tools;

pub use connect::{install_url, sign_in_command, logins, Conns, Logins, State};
pub use event::{SessionEvent, Status};
pub use local::Local;
pub use provider::{ModelError, ModelEvent, ModelProvider, Stop, ToolDef, TurnRequest};
pub use organize_progress::{Act, Progress, Step as OrganizeStep, Touched};
pub use organize::{KICKOFF as ORGANIZE_KICKOFF, organize, organize_with, Models, OrganizeReport, SESSION_TITLE};
pub use organize_agenda::HEAD as AGENDA_HEAD;
pub use organize_waiting::{waiting, Waiting};
pub use organize_due::{due, last_run, mark_run};
pub use pivot_map::{affinity, build as pivot_map, PivotMap};
pub use picks::{Picks, Target};
pub use session::{stop_turns, Chat, TurnHandle};
pub use settings::{ChatBackend, OrganizeSettings, PivotSettings, Settings, Task};
pub use tools::EMBED;
