//! 命令层（plan.md 4）：命令注册表、操作的组装与提交。只通过 `kb_domain::Store` 读写，不认识 kb-store。

mod command;
mod commands;
mod ids;
mod notes;
mod replay_cache;
mod summary;
mod tool_schema;

use std::sync::Arc;

use kb_domain::{Actor, Operation, Store, StoreError};
use serde_json::{json, Value};

pub use command::{Command, Cx, Plan};
pub use summary::{board_summary, canvas_summary};
pub use tool_schema::{describe, tool_specs, ToolSpec};

#[derive(Debug)]
pub enum Error {
    Unknown(String),
    /// 参数不对，或者按当前状态做不了（找不到节点、会成环、撤销有冲突……）。
    Plan(String),
    /// 版本过期等；`Conflict` 时调用方重新读再改。
    Store(StoreError),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown(n) => write!(f, "没有这个命令：{n}"),
            Self::Plan(m) => f.write_str(m),
            Self::Store(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// 一次调用的身份信息（plan.md 4.2 第 1 步）。
pub struct Ctx {
    pub actor: Actor,
    pub session: Option<String>,
    /// 不填就用 plan 时看到的版本：期间有别人写入就算冲突。
    pub expected_rev: Option<u64>,
    /// 不填就自动生成；重复的 id 直接返回上次结果。
    pub op_id: Option<String>,
}

impl Ctx {
    pub fn new(actor: Actor) -> Ctx {
        Ctx { actor, session: None, expected_rev: None, op_id: None }
    }
}

pub struct Engine {
    store: Arc<dyn Store>,
}

impl Engine {
    pub fn new(store: Arc<dyn Store>) -> Engine {
        Engine { store }
    }

    pub fn store(&self) -> &dyn Store {
        &*self.store
    }

    /// 所有命令的名字和参数格式。
    pub fn commands(&self) -> Vec<(&'static str, Value)> {
        commands::ALL.iter().map(|c| (c.name(), c.schema())).collect()
    }

    /// 执行一个命令。写入类的结果里带 `op`（操作 id，撤销用）和 `rev`。
    pub fn exec(&self, name: &str, args: Value, ctx: &Ctx) -> Result<Value, Error> {
        let cmd = commands::find(name).ok_or_else(|| Error::Unknown(name.into()))?;
        let snap = self.store.snapshot();
        let plan = cmd.plan(&Cx { snap: &snap, store: &*self.store }, args).map_err(Error::Plan)?;
        let mut out = plan.output;
        let (op, rev) = if plan.changes.is_empty() {
            (None, snap.rev)
        } else {
            let id = ctx.op_id.clone().unwrap_or_else(ids::new_op_id);
            let op = Operation {
                id: id.clone(),
                actor: ctx.actor,
                session: ctx.session.clone(),
                expected_rev: ctx.expected_rev.or(Some(snap.rev)),
                undoes: plan.undoes,
                changes: plan.changes,
            };
            (Some(id), self.store.apply(op).map_err(Error::Store)?)
        };
        if let Value::Object(m) = &mut out {
            m.insert("rev".into(), json!(rev));
            if let Some(op) = op {
                m.insert("op".into(), json!(op));
            }
        }
        Ok(out)
    }
}
