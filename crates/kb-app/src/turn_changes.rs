//! 一轮 AI 改了几张卡（design/ai-demo.md「AI 权限」：一轮之后那块板上出「AI 改了 N 张」）。
//! 只数演示板外面的：AI 在自己的演示板上建板、摆卡、放实例都不算（那是讲解，讲完进收集盒）；
//! 碰到用户白板上的卡（改字、挪、改大小、改样式、连线、删）才算一张。同一张卡改几下算一张。

use std::collections::BTreeSet;

use kb_domain::{demo, Change, Id, Snapshot, Store};

/// 这几条操作在演示板外面碰过的卡（笔记 id）。snap 是这一轮做完后的快照：用来认哪些实例是演示板的框。
pub fn outside_demo(store: &dyn Store, snap: &Snapshot, ops: &[String]) -> BTreeSet<Id> {
    // 演示板的框：此刻还在的那些。这一轮刚建的板也在里面（Record 在写完之后才到）。
    let frames: BTreeSet<Id> = snap.instances.iter().filter(|i| snap.nodes.get(&i.node).is_some_and(demo::is_demo)).map(|i| i.id).collect();
    let in_demo = |i: &kb_domain::Instance| i.parent.is_some_and(|p| frames.contains(&p)) || frames.contains(&i.id);
    // 只在演示板上有实例的卡（AI 为讲解新建的草稿）改字也不算。
    let only_demo = |n: Id| {
        let mut on = snap.instances.iter().filter(|i| i.node == n).peekable();
        on.peek().is_some() && on.all(in_demo)
    };
    let mut out = BTreeSet::new();
    for rec in ops.iter().filter_map(|op| store.op(op).ok().flatten()) {
        for c in &rec.op.changes {
            match c {
                Change::Note { before, after } => {
                    let n = after.as_ref().or(before.as_ref()).map(|n| &n.node);
                    if let Some(n) = n.filter(|n| !demo::is_demo(n) && !only_demo(n.id)) {
                        out.insert(n.id);
                    }
                }
                Change::Instance { before, after } => {
                    let both: Vec<&kb_domain::Instance> = before.iter().chain(after.iter()).collect();
                    if let Some(i) = both.first().filter(|_| !both.iter().any(|i| in_demo(i))) {
                        out.insert(i.node);
                    }
                }
                _ => {}
            }
        }
    }
    out
}
