//! 命令 patch：改已有卡片的标题、正文、类型或状态；改标题时顺带改别处指向它的双链。
//! 标题：不给 = 不改；给空串（全是空白也算）= 清掉，卡回到灰的"无标题"（文件名按 note::file_stem 落成"未命名"）。
//! 清标题只归用户本人（User、Cli）：AI、MCP 误给的空串当没给，不把卡名弄丢。清掉、或从空标题起名时不改双链（空标题没法被链到，改成 `[[]]` 也没有意义）。

use std::collections::BTreeSet;

use kb_domain::{link, page_anchor, Change, RelationKind, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, commands::create::is_word, notes::*};

pub struct Patch;

#[derive(Deserialize)]
struct Args {
    node: String,
    title: Option<String>,
    body: Option<String>,
    kind: Option<String>,
    status: Option<Status>,
}

impl Command for Patch {
    fn name(&self) -> &'static str {
        "patch"
    }

    fn schema(&self) -> Value {
        obj("修改已有卡片的标题、正文、类型或状态。优先用它，不要重复新建。", &[("node", id("卡片 id 或标题")), ("title", string("新标题；用户本人写空串 = 清掉标题，AI 写空串不改")), ("body", string("新正文")), ("kind", string("新类型")), ("status", one_of("新状态", &["draft", "confirmed"]))], &["node"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let id = node_id(cx.snap, &a.node)?;
        let before = note_of(cx.snap, id);
        let mut after = before.clone();
        let n = &mut after.node;
        let user = matches!(cx.ctx.actor, kb_domain::Actor::User | kb_domain::Actor::Cli);
        match a.title {
            Some(t) if !t.trim().is_empty() => n.title = t,
            Some(_) if user => n.title = String::new(),
            _ => {}
        }
        if let Some(b) = a.body {
            n.body = b;
        }
        if let Some(k) = a.kind {
            if !is_word(&k) {
                return Err("类型只能是字母数字下划线".into());
            }
            n.kind = k;
        }
        if let Some(s) = a.status {
            n.status = s;
        }
        // 改标题：所有指向旧标题的双链一起改，合成同一次操作（plan.md 3.2）。
        let (old, new) = (before.node.title.clone(), n.title.clone());
        let mut changes = Vec::new();
        if new != old && !old.is_empty() && !new.is_empty() {
            n.body = link::rename(&n.body, &old, &new).unwrap_or(n.body.clone());
            let linkers: BTreeSet<_> =
                cx.snap.relations.iter().filter(|r| r.to == id && r.from != id && r.kind == RelationKind::Reference).map(|r| r.from).collect();
            for f in linkers {
                let b = note_of(cx.snap, f);
                if let Some(body) = link::rename(&b.node.body, &old, &new) {
                    let mut a = b.clone();
                    a.node.body = body;
                    changes.push(Change::Note { before: Some(b), after: Some(a) });
                }
            }
        }
        if after != before {
            changes.insert(0, Change::Note { before: Some(before), after: Some(after) });
        }
        if changes.is_empty() {
            return Err("没有要改的内容".into());
        }
        // 正文变了的笔记：编辑页上的笔迹跟着块搬挂点，同一次操作（一次撤销）。
        let follow: Vec<Change> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Note { before: Some(b), after: Some(a) } if b.node.body != a.node.body => Some(page_anchor::follow(cx.snap.strokes.values(), a.node.id, &b.node.body, &a.node.body)),
                _ => None,
            })
            .flatten()
            .collect();
        changes.extend(follow);
        Ok(Plan::write(changes, json!({ "id": id })))
    }
}
