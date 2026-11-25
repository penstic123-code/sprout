//! 命令 undo：撤销一次操作（写入它的逆改动）。

use kb_domain::{invert_all, OpStatus, StoreError};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct Undo;

#[derive(Deserialize)]
struct Args {
    op: String,
}

impl Command for Undo {
    fn name(&self) -> &'static str {
        "undo"
    }

    fn traits(&self) -> Traits {
        Traits { raw: true, user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("撤销一次操作。", &[("op", string("操作 id"))], &["op"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let fail = |e: StoreError| e.to_string();
        let rec = cx.store.op(&a.op).map_err(fail)?.ok_or("找不到这个操作")?;
        if rec.status != OpStatus::Done || rec.op.undoes.is_some() {
            return Err("这个操作不能撤销（已撤销、还没完成，或它本身就是撤销）".into());
        }
        // 之后有没有别的操作改过同一个对象（已被撤销的、撤销操作本身不算）：有就冲突，不强撤（plan.md 4.2）。
        let keys: Vec<_> = rec.op.changes.iter().map(|c| c.key()).collect();
        for l in cx.store.ops_after(rec.rev).map_err(fail)? {
            if l.status != OpStatus::Undone && l.op.undoes.is_none() && l.op.changes.iter().any(|c| keys.contains(&c.key())) {
                return Err(format!("冲突：对象已被后来的操作 {} 改过，不能撤销", l.op.id));
            }
        }
        Ok(Plan { changes: invert_all(&rec.op.changes), output: json!({ "undone": a.op }), undoes: Some(a.op) })
    }
}
