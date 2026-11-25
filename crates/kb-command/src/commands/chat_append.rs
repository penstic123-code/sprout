//! 命令 chat_append：往对话里追加消息（会话和消息也走操作日志）。

use kb_domain::{Block, Change, Id, Message, Role};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

/// 往会话末尾按顺序追加几条消息（每条一串内容块），一次操作。流式过程中的文字增量不走这里：
/// 一条消息在模型说完（或被取消）时整条写入。工具调用和它的结果必须一起写：
/// 分两次写的话，中间被取消或别的一轮插进来，历史里就会留下没配上结果的调用（模型接口会拒绝）。
pub struct ChatAppend;

#[derive(Deserialize)]
struct Msg {
    role: Role,
    blocks: Vec<Block>,
}

#[derive(Deserialize)]
struct Args {
    session: Id,
    messages: Vec<Msg>,
}

impl Command for ChatAppend {
    fn name(&self) -> &'static str {
        "chat_append"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        let msg = obj("一条消息", &[("role", one_of("发言者", &["user", "assistant"])), ("blocks", array("内容块，每块有 type：text、canvas_ref、component_ref、tool_use、tool_result", json!({ "type": "object" })))], &["role", "blocks"]);
        obj("往对话里按顺序追加几条消息，一次写入。", &[("session", string("对话 id")), ("messages", array("要追加的消息", msg))], &["session", "messages"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.messages.is_empty() || a.messages.iter().any(|m| m.blocks.is_empty()) {
            return Err("消息不能没有内容".into());
        }
        let known = cx.store.sessions().map_err(|e| e.to_string())?.iter().any(|s| s.id == a.session);
        if !known {
            return Err("找不到这个会话".into());
        }
        let first = cx.store.messages(a.session).map_err(|e| e.to_string())?.last().map_or(1, |m| m.seq + 1);
        let msgs: Vec<Message> = a.messages.into_iter().zip(first..).map(|(m, seq)| Message { id: new_id(), session: a.session, seq, role: m.role, blocks: m.blocks }).collect();
        let ids: Vec<Id> = msgs.iter().map(|m| m.id).collect();
        Ok(Plan::write(msgs.into_iter().map(|m| Change::Message { before: None, after: Some(m) }).collect(), json!({ "ids": ids })))
    }
}
