//! 命令 redo：把被撤销操作的改动作为一次新操作再执行一遍。

use kb_domain::{OpStatus, StoreError};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

/// 重做 = 把被撤销的那次操作的正向改动再做一遍，作为一次新的普通操作（所以它自己也能撤销）。
pub struct Redo;

#[derive(Deserialize)]
struct Args {
    op: String,
}

impl Command for Redo {
    fn name(&self) -> &'static str {
        "redo"
    }

    fn traits(&self) -> Traits {
        Traits { raw: true, user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("重做一次已撤销的操作。", &[("op", string("已撤销的操作 id"))], &["op"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let fail = |e: StoreError| e.to_string();
        let rec = cx.store.op(&a.op).map_err(fail)?.ok_or("找不到这个操作")?;
        if rec.status != OpStatus::Undone {
            return Err("这个操作没有被撤销，不能重做".into());
        }
        // 和撤销同一条规矩：之后有别的操作改过同一个对象就冲突（包括已经重做过一次的那次）。
        let keys: Vec<_> = rec.op.changes.iter().map(|c| c.key()).collect();
        for l in cx.store.ops_after(rec.rev).map_err(fail)? {
            if l.status != OpStatus::Undone && l.op.undoes.is_none() && l.op.changes.iter().any(|c| keys.contains(&c.key())) {
                return Err(format!("冲突：对象已被后来的操作 {} 改过，不能重做", l.op.id));
            }
        }
        Ok(Plan::write(rec.op.changes, json!({ "redone": a.op })))
    }
}
