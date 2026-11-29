//! MCP 服务器：工具层在 `server`，`main.rs` 只管接 stdio。

mod server;

pub use server::{AppTurn, Server};
