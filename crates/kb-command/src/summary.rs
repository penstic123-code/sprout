//! 活跃白板概要：区域内卡片的 id、标题、状态，以及它们之间的关系。每轮重新生成，跟着当时的快照走。
//! 条数上限是 settings 里的一个数；超出的只说还有多少。区域里的进度组件、关系白板各一行（kb-domain 各自的 summary）。

use kb_domain::{progress, relation_board, Id, RelationKind, RelationStatus, Snapshot};

pub fn canvas_summary(snap: &Snapshot, canvas: Option<Id>, max_items: usize) -> String {
    let Some(region) = canvas.and_then(|id| snap.regions.get(&id)) else {
        return "当前白板：没有活跃白板。".into();
    };
    let mut nodes: Vec<Id> = Vec::new();
    for i in snap.instances.iter().filter(|i| i.region == region.id) {
        if !nodes.contains(&i.node) {
            nodes.push(i.node);
        }
    }
    let mut out = format!("当前白板：{}（id {}），共 {} 张卡。\n", region.name, region.id, nodes.len());
    for id in nodes.iter().take(max_items) {
        if let Some(n) = snap.nodes.get(id) {
            let status = n.status.word();
            out.push_str(&format!("- {id} 「{}」 {status}\n", n.title));
        }
    }
    if nodes.len() > max_items {
        out.push_str(&format!("（另有 {} 张没列出，用 search 找）\n", nodes.len() - max_items));
    }
    let title = |id: &Id| snap.nodes.get(id).map_or_else(|| id.to_string(), |n| n.title.clone());
    let shown = &nodes[..nodes.len().min(max_items)];
    let rels: Vec<_> = snap.relations.iter().filter(|r| r.live() && shown.contains(&r.from) && shown.contains(&r.to)).collect();
    for r in rels.iter().take(max_items) {
        let kind = match &r.kind {
            RelationKind::Semantic(s) => s.as_str(),
            k => k.theme_key(),
        };
        // 建议关系标出状态，AI 才分得清哪些是用户认过的。
        let tag = if r.status == RelationStatus::Suggested { " suggested" } else { "" };
        out.push_str(&format!("- 「{}」 --{kind}--> 「{}」{tag}\n", title(&r.from), title(&r.to)));
    }
    if rels.len() > max_items {
        out.push_str(&format!("（另有 {} 条关系没列出）\n", rels.len() - max_items));
    }
    for c in snap.components.values().filter(|c| c.region == region.id && c.kind == progress::KIND).take(max_items) {
        if let Ok(p) = serde_json::from_str::<progress::Progress>(&c.data) {
            out.push_str(&format!("- 进度 {} {}\n", c.id, p.summary()));
        }
    }
    for c in snap.components.values().filter(|c| c.region == region.id && c.kind == relation_board::KIND).take(max_items) {
        if let Ok(b) = serde_json::from_str::<relation_board::RelationBoard>(&c.data) {
            out.push_str(&format!("- 关系白板 {} {}
", c.id, b.summary()));
        }
    }
    out
}

/// 按名字或 id 找白板再出概要；不指定就取最新建的那块（id 按时间递增）。MCP 的 `board_summary` 用它。
pub fn board_summary(snap: &Snapshot, region: Option<&str>, max_items: usize) -> Result<String, String> {
    let found = match region {
        Some(key) => snap.regions.values().find(|r| r.name == key || r.id.to_string() == key).map(|r| r.id),
        None => snap.regions.keys().max().copied(),
    };
    match (found, region) {
        (None, Some(key)) => Err(format!("没有这块白板：{key}")),
        (id, _) => Ok(canvas_summary(snap, id, max_items)),
    }
}
