//! decline：用户拒绝整理留下的一条"待确认"（照 accept 的写法）：不执行那条命令，只在同一次操作里把这块记成已拒绝，
//! 所以撤销会把它还原、按钮重新出现；整理看到已拒绝的也不再重提（kb-ai `Pending`）。

use kb_domain::{Block, Change};
use serde_json::{json, Value};

use crate::command::*;
use super::accept::{message, Args};

pub struct Decline;

impl Command for Decline {
    fn name(&self) -> &'static str {
        "decline"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("拒绝整理留下的一条待确认改动（消息里第 index 块），不执行它。", &[("message", string("消息 id")), ("index", integer("消息里的第几块，从 0 起"))], &["message", "index"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let before = message(cx, a.message)?;
        let mut after = before.clone();
        let Some(Block::Proposal { accepted, declined, .. }) = after.blocks.get_mut(a.index) else { return Err("这一块不是待确认的改动".into()) };
        if *accepted || *declined {
            return Err("这一条已经处理过了".into());
        }
        *declined = true;
        Ok(Plan::write(vec![Change::Message { before: Some(before), after: Some(after) }], json!({})))
    }
}
