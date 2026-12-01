//! 命令 undo：撤销一批操作（写入它们合起来的逆改动，一个操作、一次事务）。

use kb_domain::{fold_all, invert_all, Change, OpStatus, StoreError};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct Undo;

#[derive(Deserialize)]
struct Args {
    ops: Vec<String>,
}

impl Command for Undo {
    fn name(&self) -> &'static str {
        "undo"
    }

    fn traits(&self) -> Traits {
        Traits { raw: true, user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("撤销一批操作（按给出的顺序是它们发生的顺序，倒着撤，合成一个操作；任何一条撤不了就整批不动）。", &[("ops", array("操作 id 列表", id("操作 id")))], &["ops"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.ops.is_empty() {
            return Err("没有要撤销的操作".into());
        }
        let fail = |e: StoreError| e.to_string();
        let mut recs = Vec::new();
        for op in &a.ops {
            let rec = cx.store.op(op).map_err(fail)?.ok_or("找不到这个操作")?;
            if rec.status != OpStatus::Done || !rec.op.undoes.is_empty() {
                return Err("这个操作不能撤销（已撤销、还没完成，或它本身就是撤销）".into());
            }
            recs.push(rec);
        }
        // 之后有没有别的操作改过同一个对象（已被撤销的、撤销操作本身不算）：有就冲突，不强撤（plan.md 4.2）。
        // 同批的操作互相不算：它们一起撤，后面的改动随同一个操作回去。
        for rec in &recs {
            let keys: Vec<_> = rec.op.changes.iter().map(|c| c.key()).collect();
            let hits = cx.store.conflicts_after(rec.rev, &keys).map_err(fail)?;
            if let Some(l) = hits.iter().find(|l| !a.ops.contains(l)) {
                return Err(format!("冲突：对象已被后来的操作 {l} 改过，不能撤销"));
            }
        }
        // 倒着撤：版本大的先回去；同一对象的几条逆改动折成一条，库里一次操作每个对象只有一条。
        recs.sort_by_key(|r| r.rev);
        let changes: Vec<Change> = fold_all(recs.iter().rev().flat_map(|r| invert_all(&r.op.changes)).collect());
        Ok(Plan { changes, output: json!({ "undone": a.ops }), undoes: a.ops })
    }
}
