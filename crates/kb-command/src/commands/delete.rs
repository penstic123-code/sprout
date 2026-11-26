//! delete：删白板上的卡或区域（浮条"⋯"和右键菜单的"删除"）。一次操作，撤销一下全回来。
//! 删的是那张卡本身（笔记、它的全部实例）和连着它的线：别的笔记里指向它的关系一并拿掉。
//! 删区域只删区域这一张枢纽卡：里面的卡留在原处，由 `nest::follow`（第 4 条，父实例被删）挂到上一层并换算位置。

use std::collections::BTreeSet;

use kb_domain::{Change, Id};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, notes::note_of};

pub struct Delete;

#[derive(Deserialize)]
struct Args {
    instances: Vec<Id>,
}

impl Command for Delete {
    fn name(&self) -> &'static str {
        "delete"
    }

    /// 删除只归用户本人（AI、MCP 不能删卡：先记录、每天整理，原始材料不丢）。
    fn traits(&self) -> Traits {
        Traits { user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("删掉白板上的几张卡或区域（连同连着它们的线）。删区域不删里面的卡。", &[("instances", ids("要删的实例 id"))], &["instances"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let nodes: BTreeSet<Id> = a.instances.iter().filter_map(|&i| cx.snap.instance(i)).map(|i| i.node).collect();
        if nodes.is_empty() {
            return Err("没有要删的卡".into());
        }
        let mut changes: Vec<Change> = Vec::new();
        for &n in &nodes {
            changes.push(Change::Note { before: Some(note_of(cx.snap, n)), after: None });
            changes.extend(cx.snap.instances.iter().filter(|i| i.node == n).map(|i| Change::Instance { before: Some(i.clone()), after: None }));
            // 编辑页上画的笔迹跟着笔记走（撤销删除时一起回来）。
            changes.extend(cx.snap.strokes.values().filter(|s| s.page.as_ref().is_some_and(|p| p.note == n)).map(|s| Change::Stroke { before: Some(s.clone()), after: None }));
        }
        // 别的笔记里指向被删卡的线：从那些笔记里拿掉。
        let sources: BTreeSet<Id> = cx.snap.relations.iter().filter(|r| nodes.contains(&r.to) && !nodes.contains(&r.from)).map(|r| r.from).collect();
        for s in sources {
            let before = note_of(cx.snap, s);
            let mut after = before.clone();
            after.relations.retain(|r| !nodes.contains(&r.to));
            changes.push(Change::Note { before: Some(before), after: Some(after) });
        }
        Ok(Plan::write(changes, json!({ "deleted": nodes })))
    }
}
