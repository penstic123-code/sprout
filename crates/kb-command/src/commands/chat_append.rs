//! 命令 chat_append：往对话里追加一条消息（会话和消息也走操作日志）。

use kb_domain::{Block, Change, Id, Message, Role};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

/// 往会话末尾追加一条消息（一串内容块）。流式过程中的文字增量不走这里：
/// 一条消息在模型说完（或被取消）时整条写入一次，操作日志里一条消息一条记录。
pub struct ChatAppend;

#[derive(Deserialize)]
struct Args {
    session: Id,
    role: Role,
    blocks: Vec<Block>,
}

impl Command for ChatAppend {
    fn name(&self) -> &'static str {
        "chat_append"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("往对话里追加一条消息。", &[("session", string("对话 id")), ("role", one_of("发言者", &["user", "assistant"])), ("blocks", array("内容块，每块有 type：text、canvas_ref、component_ref、tool_use、tool_result", json!({ "type": "object" })))], &["session", "role", "blocks"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.blocks.is_empty() {
            return Err("消息不能没有内容".into());
        }
        let known = cx.store.sessions().map_err(|e| e.to_string())?.iter().any(|s| s.id == a.session);
        if !known {
            return Err("找不到这个会话".into());
        }
        let seq = cx.store.messages(a.session).map_err(|e| e.to_string())?.last().map_or(1, |m| m.seq + 1);
        let id = new_id();
        let m = Message { id, session: a.session, seq, role: a.role, blocks: a.blocks };
        Ok(Plan::write(vec![Change::Message { before: None, after: Some(m) }], json!({ "id": id, "seq": seq })))
    }
}
