//! merge：两张卡写的是同一件事时合并（design/organize.md 去重）。留 `keep`，把 `drop` 独有的段落接在 keep 正文后面；
//! drop 变成 `status: merged` + `merged_into`，文件留着；指向 drop 的语义关系、包含、双链和白板实例都改指 keep。
//! 一次操作，撤销即恢复。整理会话里它只记成"待确认"（`[organize] confirm`），用户确认后才执行。

use std::collections::BTreeSet;

use kb_domain::{link, Change, Note, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, notes::*};

pub struct Merge;

#[derive(Deserialize)]
struct Args {
    keep: String,
    drop: String,
}

/// drop 里 keep 没有的段落（按空行分段，原样比较），接在 keep 后面。
fn merged_body(keep: &str, drop: &str) -> String {
    let mut body = keep.to_string();
    for p in drop.split("\n\n").map(str::trim).filter(|p| !p.is_empty() && !keep.contains(*p)) {
        body = if body.trim().is_empty() { p.to_string() } else { format!("{}\n\n{p}", body.trim_end()) };
    }
    body
}

impl Command for Merge {
    fn name(&self) -> &'static str {
        "merge"
    }

    fn schema(&self) -> Value {
        obj(
            "两张卡写的是同一件事时合并：保留 keep，drop 独有的段落并进 keep，drop 标成 merged（文件保留，可撤销），指向 drop 的关系、双链和白板上的卡都改指 keep。",
            &[("keep", string("保留的卡片 id 或标题")), ("drop", string("被并进去的卡片 id 或标题"))],
            &["keep", "drop"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let (keep, drop) = (node_id(cx.snap, &a.keep)?, node_id(cx.snap, &a.drop)?);
        let (k, d) = (&cx.snap.nodes[&keep], &cx.snap.nodes[&drop]);
        if keep == drop || k.status.retired() || d.status.retired() {
            return Err("要两张不同的、没被合并或取代的卡".into());
        }
        let dropped = note_of(cx.snap, drop);
        // 指向 drop 的卡（语义、包含、双链）都要改；keep 自己也在里面（它要收下 drop 的正文和关系）。
        let linkers: BTreeSet<_> = cx.snap.relations.iter().filter(|r| r.to == drop && r.from != drop).map(|r| r.from).chain([keep]).collect();
        let mut changes = Vec::new();
        for f in linkers {
            let before = note_of(cx.snap, f);
            let mut after = before.clone();
            if f == keep {
                after.node.body = merged_body(&after.node.body, &dropped.node.body);
                after.relations.extend(dropped.relations.iter().map(|r| kb_domain::Relation { from: keep, ..r.clone() }));
                // 被并掉的卡有、留下的卡没有的属性也收下（不然它的 due 会从"今天"里消失）；两边都有的留 keep 的。
                let extra: Vec<_> = dropped.props.iter().filter(|(k, _)| !after.props.iter().any(|(x, _)| x == k)).cloned().collect();
                after.props.extend(extra);
            }
            after.relations.iter_mut().filter(|r| r.to == drop).for_each(|r| r.to = keep);
            if d.title != k.title {
                after.node.body = link::rename(&after.node.body, &d.title, &k.title).unwrap_or(after.node.body);
            }
            let after = tidy(after);
            if after != before {
                changes.push(Change::Note { before: Some(before), after: Some(after) });
            }
        }
        let gone = Note { node: kb_domain::Node { status: Status::Merged { into: keep }, ..dropped.node.clone() }, relations: vec![], props: dropped.props.clone() };
        changes.push(Change::Note { before: Some(dropped), after: Some(gone) });
        // 白板上的 drop：同一块白板已经有 keep 就拿掉，否则改成 keep。
        for i in cx.snap.instances.iter().filter(|i| i.node == drop) {
            let has_keep = cx.snap.instances.iter().any(|j| j.node == keep && j.region == i.region);
            let after = (!has_keep).then(|| kb_domain::Instance { node: keep, ..i.clone() });
            changes.push(Change::Instance { before: Some(i.clone()), after });
        }
        if makes_cycle(cx.snap, &changes, keep) {
            return Err("合并后包含关系会成环".into());
        }
        Ok(Plan::write(changes, json!({ "keep": keep, "drop": drop, "summary": format!("合并「{}」到「{}」", d.title, k.title) })))
    }
}
