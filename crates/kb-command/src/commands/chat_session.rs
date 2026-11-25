//! 命令 chat_session：新建一个对话。

use kb_domain::{Change, Session};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

/// 新建会话。会话也走操作日志，所以建会话的操作能撤销、能查是谁建的。
pub struct ChatSession;

#[derive(Deserialize)]
struct Args {
    #[serde(default)]
    title: String,
}

impl Command for ChatSession {
    fn name(&self) -> &'static str {
        "chat_session"
    }

    fn schema(&self) -> Value {
        obj("新建一个对话。", &[("title", string("标题，可省略"))], &[])
    }

    fn plan(&self, _cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let id = new_id();
        Ok(Plan::write(vec![Change::Session { before: None, after: Some(Session { id, title: a.title }) }], json!({ "id": id })))
    }
}
