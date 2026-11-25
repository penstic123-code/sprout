//! accept：用户确认整理留下的一条"待确认"（消息里的 `Block::Proposal`，design/organize.md 结构变化）。
//! 照当前状态重新 plan 那条命令，同一次操作里把这块记成已确认，所以撤销会把两样一起还原、按钮重新出现。

use kb_domain::{Block, Change, Id, Message};
use serde::Deserialize;
use serde_json::Value;

use crate::{command::*, commands::find};

pub struct Accept;

/// accept 和 decline 共用：哪条消息的哪一块。
#[derive(Deserialize)]
pub(super) struct Args {
    pub(super) message: Id,
    pub(super) index: usize,
}

pub(super) fn message(cx: &Cx, id: Id) -> Result<Message, String> {
    for s in cx.store.sessions().map_err(|e| e.to_string())? {
        if let Some(m) = cx.store.messages(s.id).map_err(|e| e.to_string())?.into_iter().find(|m| m.id == id) {
            return Ok(m);
        }
    }
    Err("找不到这条消息".into())
}

impl Command for Accept {
    fn name(&self) -> &'static str {
        "accept"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("确认整理留下的一条待确认改动（消息里第 index 块），照当前状态执行它。", &[("message", string("消息 id")), ("index", integer("消息里的第几块，从 0 起"))], &["message", "index"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let before = message(cx, a.message)?;
        let mut after = before.clone();
        let Some(Block::Proposal { tool, input, accepted, declined, .. }) = after.blocks.get_mut(a.index) else { return Err("这一块不是待确认的改动".into()) };
        if *accepted || *declined {
            return Err("这一条已经处理过了".into());
        }
        *accepted = true;
        let cmd = find(tool).filter(|c| c.traits().composable()).ok_or_else(|| format!("不能确认的命令：{tool}"))?;
        crate::admit(cmd, cx.ctx)?;
        let args: Value = serde_json::from_str(input).map_err(|e| format!("参数坏了：{e}"))?;
        crate::schema::validate(&cmd.schema(), &args)?;
        let mut plan = cmd.plan(cx, args)?;
        plan.changes.push(Change::Message { before: Some(before), after: Some(after) });
        Ok(plan)
    }
}
