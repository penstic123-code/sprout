//! 一个库一个主人（docs/architecture.md 3.1）：同一时刻只有一个进程拥有一个知识库（锁在 kb-store `owner.rs`），
//! 别的进程（kb-cli、kb-mcp）经本机命名管道把命令调用转发给它，在主人的命令线程上执行、进同一份操作日志和撤销。
//! `pipe` 只管传 JSON；`call` 是说的话和主人怎么答；`view` 是用户正在看什么、怎么排成文字；`link` 是"连上主人或者自己当主人"。

mod call;
mod link;
mod pipe;
mod view;

pub use call::{answer, board_summary_schema, Answer, Call, Msg, BOARD_SUMMARY, HERE, MCP_DENY};
pub use link::{claim, serve, Link, Own};
pub use pipe::Listener;
pub use view::View;
