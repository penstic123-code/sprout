//! 活跃白板概要：区域内卡片的 id、标题、状态，以及它们之间的关系，跟着当时的快照走。
//! 条数上限是 settings 里的一个数；超出的只说还有多少。区域里的进度组件、关系白板、视图各一行（kb-domain 各自的 summary）。
//! 每一项都是写法固定的一行，第一行写是哪块白板：AI 那边只发变化（design/tokens.md 第 1 节），按行比较、叠加（`summary_delta`）。

use std::collections::HashSet;

use kb_domain::{progress, relation_board, sheet, view, Id, RelationKind, RelationStatus, Snapshot};

use crate::{view_rows, Settings};

/// 概要的行（不带换行）。第一行只写是哪块白板、不含会变的数字：换没换白板就看它。
pub fn canvas_summary(snap: &Snapshot, settings: &Settings, canvas: Option<Id>, max_items: usize) -> Vec<String> {
    let Some(region) = canvas.and_then(|id| snap.regions.get(&id)) else {
        return vec!["当前白板：没有活跃白板。".into()];
    };
    let mut seen: HashSet<Id> = HashSet::new();
    let nodes: Vec<Id> = snap.instances.iter().filter(|i| i.region == region.id).map(|i| i.node).filter(|n| seen.insert(*n)).collect();
    let mut out = vec![format!("当前白板：{}（id {}）", region.name, region.id), format!("共 {} 张卡。", nodes.len())];
    for id in nodes.iter().take(max_items) {
        if let Some(n) = snap.nodes.get(id) {
            let status = n.status.word();
            out.push(format!("- {id} 「{}」 {status}", n.title));
        }
    }
    if nodes.len() > max_items {
        out.push(format!("（另有 {} 张没列出，用 search 找）", nodes.len() - max_items));
    }
    let title = |id: &Id| snap.nodes.get(id).map_or_else(|| id.to_string(), |n| n.title.clone());
    let shown: HashSet<Id> = nodes.iter().take(max_items).copied().collect();
    let rels: Vec<_> = snap.relations.iter().filter(|r| r.live() && shown.contains(&r.from) && shown.contains(&r.to)).collect();
    for r in rels.iter().take(max_items) {
        let kind = match &r.kind {
            RelationKind::Semantic(s) => s.as_str(),
            k => k.theme_key(),
        };
        // 建议关系标出状态，AI 才分得清哪些是用户认过的。
        let tag = if r.status == RelationStatus::Suggested { " suggested" } else { "" };
        out.push(format!("- 「{}」 --{kind}--> 「{}」{tag}", title(&r.from), title(&r.to)));
    }
    if rels.len() > max_items {
        out.push(format!("（另有 {} 条关系没列出）", rels.len() - max_items));
    }
    for c in snap.components.values().filter(|c| c.region == region.id && c.kind == progress::KIND).take(max_items) {
        if let Ok(p) = serde_json::from_str::<progress::Progress>(&c.data) {
            out.push(format!("- 进度 {} {}", c.id, p.summary()));
        }
    }
    for c in snap.components.values().filter(|c| c.region == region.id && c.kind == relation_board::KIND).take(max_items) {
        if let Ok(b) = serde_json::from_str::<relation_board::RelationBoard>(&c.data) {
            out.push(format!("- 关系白板 {} {}", c.id, b.summary()));
        }
    }
    for c in snap.components.values().filter(|c| c.region == region.id && c.kind == sheet::KIND).take(max_items) {
        if let Ok(t) = serde_json::from_str::<sheet::Sheet>(&c.data) {
            out.push(format!("- 表格 {} {}", c.id, t.summary()));
        }
    }
    let today = crate::clock::today();
    for c in snap.components.values().filter(|c| c.region == region.id && c.kind == view::KIND).take(max_items) {
        if let Ok(v) = serde_json::from_str::<view::View>(&c.data) {
            let cards = view_rows::rows(snap, &v, settings, &today, &[]).map_or(0, |r| r.len());
            out.push(format!("- 视图 {} {}", c.id, v.summary(cards)));
        }
    }
    out
}

/// 从模型已知的那份到现在的变化：去掉的行写 `- 行`，新增的写 `+ 行`（先去后加）。一样就是空的。
pub fn summary_delta(known: &[String], now: &[String]) -> Vec<String> {
    let removed = known.iter().filter(|l| !now.contains(l)).map(|l| format!("- {l}"));
    let added = now.iter().filter(|l| !known.contains(l)).map(|l| format!("+ {l}"));
    removed.chain(added).collect()
}

/// 按名字或 id 找白板再出概要；不指定就取最新建的那块白板（id 按时间递增）。MCP 的 `board_summary` 用它。
pub fn board_summary(snap: &Snapshot, settings: &Settings, region: Option<&str>, max_items: usize) -> Result<String, String> {
    let found = match region {
        Some(key) => snap.region_named(key).map(|r| r.id),
        // 页面不是白板（design/views.md「页面」）：不指定时只在白板里挑。
        None => snap.regions.values().filter(|r| r.page.is_none()).map(|r| r.id).max(),
    };
    match (found, region) {
        (None, Some(key)) => Err(format!("没有这块白板：{key}")),
        (id, _) => Ok(canvas_summary(snap, settings, id, max_items).join("\n")),
    }
}
