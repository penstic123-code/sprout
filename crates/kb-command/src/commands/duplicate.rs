//! duplicate：复制白板上的卡或区域（浮条"⋯"和右键菜单的"复制"）。一次操作，撤销一下全回来。
//! 复制的是一张新卡（新笔记、新实例，标题后加"副本"，正文、属性、样式照抄；别名和闪卡标记不抄），落在原处错开 `offset`。
//! 区域连里面的卡一起复制（含包含关系），里面的卡位置是框里的局部坐标，不用挪。

use std::collections::HashMap;

use kb_domain::{deck, Change, Id, Instance, Node, Note, Relation, RelationKind};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id, notes::note_of};

pub struct Duplicate;

#[derive(Deserialize)]
struct Args {
    instances: Vec<Id>,
    /// 复制出来的错开多少（世界单位）。
    offset: [f64; 2],
}

/// 新卡标题的后缀。
const COPY: &str = " 副本";

impl Command for Duplicate {
    fn name(&self) -> &'static str {
        "duplicate"
    }

    fn schema(&self) -> Value {
        obj("复制白板上的几张卡或区域（区域连里面的卡）。返回新实例的 id。", &[("instances", ids("要复制的实例 id")), ("offset", pair("复制出来错开多少 [x, y]"))], &["instances", "offset"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let snap = cx.snap;
        // 选中的实例里祖先也在里面的不单独复制（跟着祖先那一份走）。
        let is_under = |i: &Instance| {
            let mut up = i.parent;
            while let Some(p) = up {
                if a.instances.contains(&p) {
                    return true;
                }
                up = snap.instance(p).and_then(|x| x.parent);
            }
            false
        };
        let tops: Vec<&Instance> = a.instances.iter().filter_map(|&i| snap.instance(i)).filter(|i| !is_under(i)).collect();
        if tops.is_empty() {
            return Err("没有要复制的卡".into());
        }
        // 要复制的全部实例：顶上这几个加它们的后代（按空间父级往下找）。
        let mut todo: Vec<&Instance> = tops.clone();
        let mut k = 0;
        while k < todo.len() {
            let id = todo[k].id;
            todo.extend(snap.instances.iter().filter(|i| i.parent == Some(id)));
            k += 1;
        }
        let nodes: HashMap<Id, Id> = todo.iter().map(|i| (i.node, new_id())).collect();
        let insts: HashMap<Id, Id> = todo.iter().map(|i| (i.id, new_id())).collect();
        let mut changes = Vec::new();
        for (&old, &new) in &nodes {
            let src = note_of(snap, old);
            let mut props = src.props.clone();
            props.retain(|(k, _)| k != deck::MARK && k != deck::DECK);
            let node = Node { id: new, title: format!("{}{COPY}", src.node.title), aliases: vec![], ..src.node.clone() };
            // 包含关系只留复制出来的这几张之间的。
            let relations = src.relations.iter().filter(|r| r.kind == RelationKind::Contains).filter_map(|r| Some(Relation::new(new, *nodes.get(&r.to)?, RelationKind::Contains))).collect();
            changes.push(Change::Note { before: None, after: Some(Note { node, relations, props }) });
        }
        for i in &todo {
            let top = tops.iter().any(|t| t.id == i.id);
            let pos = if top { [i.pos[0] + a.offset[0], i.pos[1] + a.offset[1]] } else { i.pos };
            let parent = i.parent.map(|p| insts.get(&p).copied().unwrap_or(p));
            changes.push(Change::Instance { before: None, after: Some(Instance { id: insts[&i.id], node: nodes[&i.node], parent, pos, ..(*i).clone() }) });
        }
        let made: Vec<Id> = tops.iter().map(|t| insts[&t.id]).collect();
        Ok(Plan::write(changes, json!({ "instances": made })))
    }
}
