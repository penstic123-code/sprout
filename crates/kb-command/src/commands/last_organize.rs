//! last_organize：最近一轮每日整理摆上白板的卡（只读，收集盒页的"昨晚整理"一行，ui-redesign.md「收集盒规矩」）。
//! 认法：整理会话（`ORGANIZE_SESSION`）里 AI 做的操作，从最新一个往前，相邻两个隔得不超过 `[inbox] run_gap` 秒的算同一轮
//! （整理一天一次、一轮几分钟，操作日志不记"哪一轮"，也不必记）。每张摆上去的卡带它那次操作的 id：
//! 逐张撤回就是已有的 `undo { op }`（整理逐条调用命令，一次 `place` 一个操作；夹在 batch 里的几张同撤）。已撤回的不再列。

use kb_domain::{Actor, Change, OpStatus, ORGANIZE_SESSION};
use serde_json::{json, Value};

use crate::command::*;

pub struct LastOrganize;

impl Command for LastOrganize {
    fn name(&self) -> &'static str {
        "last_organize"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("最近一轮每日整理摆上白板的卡：at（这一轮最后一个操作的 Unix 秒）、placed（每张：op、node、title、region、name）。逐张撤回用 undo { op }。", &[], &[])
    }

    fn plan(&self, cx: &Cx, _args: Value) -> Result<Plan, String> {
        let fail = |e: kb_domain::StoreError| e.to_string();
        let Some(session) = cx.store.sessions().map_err(fail)?.into_iter().find(|s| s.title == ORGANIZE_SESSION) else {
            return Ok(Plan::read(json!({ "at": null, "placed": [] })));
        };
        let sid = session.id.to_string();
        let ms = |id: &str| id.parse::<ulid::Ulid>().ok().map(|u| u.timestamp_ms() as i64);
        let mut ops: Vec<_> = cx.store.readable_ops_after(0).map_err(fail)?.into_iter().filter(|r| r.op.session.as_deref() == Some(&sid) && r.op.actor == Actor::Ai && r.op.undoes.is_empty()).filter_map(|r| Some((ms(&r.op.id)?, r))).collect();
        ops.sort_by_key(|(t, _)| *t);
        let gap = cx.settings.inbox.run_gap * 1000;
        // 从最新往前收，隔得太远就是上一轮。
        let mut run = Vec::new();
        for (t, r) in ops.iter().rev() {
            if run.last().is_some_and(|(prev, _): &(i64, _)| prev - t > gap) {
                break;
            }
            run.push((*t, r));
        }
        let at = run.first().map(|(t, _)| t / 1000);
        let mut placed = Vec::new();
        for (_, r) in run.iter().rev().filter(|(_, r)| r.status == OpStatus::Done) {
            for c in &r.op.changes {
                let Change::Instance { before: None, after: Some(i) } = c else { continue };
                let (Some(n), Some(reg)) = (cx.snap.nodes.get(&i.node), cx.snap.regions.get(&i.region)) else { continue };
                placed.push(json!({ "op": r.op.id, "node": n.id, "title": n.title, "region": reg.id, "name": reg.name }));
            }
        }
        Ok(Plan::read(json!({ "at": at, "placed": placed })))
    }
}
