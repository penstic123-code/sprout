//! 命令 redo：把一批被撤销操作的改动合成一次新操作再执行一遍。

use kb_domain::{fold_all, Change, OpStatus, StoreError};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

/// 重做 = 把被撤销的那几次操作的正向改动按原顺序再做一遍，作为一次新的普通操作（所以它自己也能撤销）。
pub struct Redo;

#[derive(Deserialize)]
struct Args {
    ops: Vec<String>,
}

impl Command for Redo {
    fn name(&self) -> &'static str {
        "redo"
    }

    fn traits(&self) -> Traits {
        Traits { raw: true, user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("重做一批已撤销的操作（合成一个操作；任何一条做不了就整批不动）。", &[("ops", array("已撤销的操作 id 列表", id("操作 id")))], &["ops"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.ops.is_empty() {
            return Err("没有要重做的操作".into());
        }
        let fail = |e: StoreError| e.to_string();
        let mut recs = Vec::new();
        for op in &a.ops {
            let rec = cx.store.op(op).map_err(fail)?.ok_or("找不到这个操作")?;
            if rec.status != OpStatus::Undone {
                return Err("这个操作没有被撤销，不能重做".into());
            }
            recs.push(rec);
        }
        // 和撤销同一条规矩：之后有别的操作改过同一个对象就冲突（包括已经重做过一次的那次）。
        for rec in &recs {
            let keys: Vec<_> = rec.op.changes.iter().map(|c| c.key()).collect();
            if let Some(l) = cx.store.conflicts_after(rec.rev, &keys).map_err(fail)?.first() {
                return Err(format!("冲突：对象已被后来的操作 {l} 改过，不能重做"));
            }
        }
        recs.sort_by_key(|r| r.rev);
        let changes: Vec<Change> = fold_all(recs.into_iter().flat_map(|r| r.op.changes).collect());
        Ok(Plan::write(changes, json!({ "redone": a.ops })))
    }
}
