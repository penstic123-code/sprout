//! 一轮 AI 改了几张卡（design/ai-demo.md「AI 权限」：一轮之后那块板上出「AI 改了 N 张」）。
//! 只数演示板外面的：AI 在自己的演示板上建板、摆卡、放实例都不算（那是讲解，讲完进收集盒）；
//! 碰到用户白板上的卡（改字、挪、改大小、改样式、连线、删）才算一张。同一张卡改几下算一张。
//! 同时记下改在哪几张地图上（`board::map_of`，和镜头的 `here` 同一个说法：None = 主地图，Some = 单独打开的那张）：
//! 地图里不管嵌几层子白板，改动都算在这张地图上，那条出在它上面（ai_board_view.rs）。只在收集盒里的草稿没有地图，boards 留空 = 哪张地图都出。

use std::collections::BTreeSet;

use kb_domain::{demo, Change, Id, Snapshot, Store};

/// 命令线程回给界面的一轮改动（`Reply::AiChanged`）：这一轮的操作（撤回时原样交回）、几张卡、改在哪几张地图上。
#[derive(Clone, Debug)]
pub struct Changed {
    pub ops: Vec<String>,
    pub n: usize,
    pub boards: Vec<Option<Id>>,
}

/// 演示板外面碰过的卡（笔记 id）和它们在哪几张地图上（`map_of`，None = 主地图）。
#[derive(Default)]
pub struct Touched {
    pub cards: BTreeSet<Id>,
    pub boards: BTreeSet<Option<Id>>,
}

/// 这几条操作在演示板外面碰过的卡。snap 是这一轮做完后的快照：用来认哪些实例是演示板的框。
pub fn outside_demo(store: &dyn Store, snap: &Snapshot, ops: &[String]) -> Touched {
    // 演示板的框：此刻还在的那些。这一轮刚建的板也在里面（Record 在写完之后才到）。
    let frames: BTreeSet<Id> = snap.instances.iter().filter(|i| snap.nodes.get(&i.node).is_some_and(demo::is_demo)).map(|i| i.id).collect();
    let in_demo = |i: &kb_domain::Instance| i.parent.is_some_and(|p| frames.contains(&p)) || frames.contains(&i.id);
    // 只在演示板上有实例的卡（AI 为讲解新建的草稿）改字也不算。
    let only_demo = |n: Id| {
        let mut on = kb_domain::board::placed(snap, n).peekable();
        on.peek().is_some() && on.all(in_demo)
    };
    let mut out = Touched::default();
    for rec in ops.iter().filter_map(|op| store.op(op).ok().flatten()) {
        for c in &rec.op.changes {
            match c {
                Change::Note { before, after } => {
                    let n = after.as_ref().or(before.as_ref()).map(|n| &n.node);
                    if let Some(n) = n.filter(|n| !demo::is_demo(n) && !only_demo(n.id)) {
                        out.cards.insert(n.id);
                        // 改字：这张卡摆着的那几块板（演示板里那份不算）。
                        out.boards.extend(kb_domain::board::placed(snap, n.id).filter(|i| !in_demo(i)).map(|i| kb_domain::board::map_of(snap, i)));
                    }
                }
                Change::Instance { before, after } => {
                    let both: Vec<&kb_domain::Instance> = before.iter().chain(after.iter()).collect();
                    if let Some(i) = both.first().filter(|_| !both.iter().any(|i| in_demo(i))) {
                        out.cards.insert(i.node);
                        out.boards.extend(both.iter().map(|i| kb_domain::board::map_of(snap, i)));
                    }
                }
                _ => {}
            }
        }
    }
    out
}
