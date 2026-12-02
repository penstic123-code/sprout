//! 两种本机 CLI 读出来的同一种事件：各自的解析器（claude_code/stream.rs、codex/stream.rs）把自己的一行 JSON 变成这些，
//! 会话循环（local/mod.rs）和不带工具的问答（local/text.rs）只认这里。失败归类也在这里，两种共用一份。

use kb_domain::{Block, Tokens};

use super::Local;
use crate::event::Status;

/// 本机的知识库工具在 CLI 里的服务器名；两种 CLI 都用它。
pub(crate) const SERVER: &str = "knowledge";

#[derive(Debug, PartialEq)]
pub(crate) enum Event {
    /// 开场：CLI 的会话 id（续聊用）、实际用的模型（不报就是空）、知识库工具接上了没有。
    Init { session: String, model: String, connected: bool },
    /// 文字增量（只给界面；落库用收齐的 `Blocks`）。不分段吐字的 CLI 在一段话收齐时整段发一次。
    Delta(String),
    /// 用量：Claude Code 每次模型请求一条，Codex 每轮一条。
    Usage(Tokens),
    /// 收齐的回答块：文字、工具调用（工具名已去掉服务器前缀，和软件内 AI 的工具名一样）。
    Blocks(Vec<Block>),
    /// 工具结果。
    Results(Vec<Block>),
    /// 最后一行。`failed` = None 是正常说完。
    End { failed: Option<Status> },
}

/// 一种 CLI 的输出解析器：一行进、几个事件出。只读不做事。
pub(crate) trait Parse {
    fn line(&mut self, line: &str) -> Vec<Event>;
}

/// 失败归哪一类：先看 CLI 报的种类，再看它说的话。认不出的原样交给用户看。两种 CLI 的说法放在同一张词表里。
pub(crate) fn failure(cli: Local, kind: Option<&str>, rejected: bool, said: &str) -> Status {
    let low = said.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    if kind == Some("authentication_failed") || has(&["/login", "not logged in", "invalid api key", "authentication_error", "oauth token", "codex login", "401 unauthorized"]) {
        Status::CliLogin(cli)
    } else if rejected || kind == Some("rate_limit") || has(&["usage limit", "hit your limit", "limit reached", "rate_limit", "usage_limit", "quota"]) {
        Status::CliLimit(cli)
    } else {
        Status::Failed(said.chars().take(300).collect())
    }
}

/// JSON 里的字符串字段（缺了或不是字符串就是空）：两种 CLI 的解析器共用。
pub(crate) fn plain(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}
