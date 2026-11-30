//! 活跃白板概要：区域内卡片的 id、标题、状态，以及它们之间的关系，跟着当时的快照走。
//! 条数上限是 settings 里的一个数；卡超出时按主题分组列（design/tokens.md 第 6 节），剩下没进组的卡超出的只说还有多少。区域里的进度组件、关系白板、视图各一行（kb-domain 各自的 summary）。
//! 每一项都是写法固定的一行，第一行写是哪块白板：AI 那边只发变化（design/tokens.md 第 1 节），按行比较、叠加（`summary_delta`）。

use std::collections::{BTreeMap, HashSet};

use kb_domain::{progress, relation_board, sheet, view, Id, Instance, RelationKind, RelationStatus, Snapshot};

use crate::{view_rows, Settings};

/// 概要的行（不带换行）。第一行只写是哪块白板、不含会变的数字：换没换白板就看它。
pub fn canvas_summary(snap: &Snapshot, settings: &Settings, canvas: Option<Id>, max_items: usize) -> Vec<String> {
    // `canvas` 是区域（白板）或框实例（子白板）。子白板只列框里面的卡（含更深层的）。
    let found = canvas.and_then(|id| match snap.regions.get(&id) {
        Some(r) => Some((r, None)),
        None => snap.instance(id).and_then(|i| Some((snap.regions.get(&i.region)?, Some(i)))),
    });
    let Some((region, frame)) = found else {
        return vec!["当前白板：没有活跃白板。".into()];
    };
    let inside = |i: &Instance| match frame {
        Some(f) => std::iter::successors(i.parent, |p| snap.instance(*p).and_then(|x| x.parent)).any(|p| p == f.id),
        // 没保留的演示板不在主白板上（kb-domain demo.rs `hidden`）：它和板里的卡不当这块白板的卡报给 AI。
        None => !kb_domain::demo::hidden(snap, i),
    };
    let mut seen: HashSet<Id> = HashSet::new();
    let nodes: Vec<Id> = snap.instances.iter().filter(|i| i.region == region.id && inside(i)).map(|i| i.node).filter(|n| seen.insert(*n)).collect();
    let head = match frame {
        // 往子白板里放卡要两个参数（place 的 region 和 parent），直接写在第一行，模型不用另查。
        Some(f) => format!("当前子白板：{}（框实例 id {}，在白板「{}」里；往里放卡时 place 的 region 写这个白板名、parent 写框实例 id）", snap.nodes.get(&f.node).map_or("", |n| n.title.as_str()), f.id, region.name),
        None => format!("当前白板：{}（id {}）", region.name, region.id),
    };
    let mut out = vec![head, format!("共 {} 张卡。", nodes.len())];
    let total = nodes.len();
    // 超过上限：白板上的卡按所属主题成组，每组一行（组名、成员数、主题卡正文第一段当组摘要）；组员不再单列，不在任何组里的卡照常一行一张。
    let nodes = if total > max_items { group_lines(snap, &nodes, &mut out) } else { nodes };
    for id in nodes.iter().take(max_items) {
        if let Some(n) = snap.nodes.get(id) {
            let status = n.status.word();
            out.push(format!("- {id} 「{}」 {status}", n.title));
        }
    }
    if nodes.len() > max_items {
        out.push(format!("（另有 {} 张没列出，用 search 找；list 加白板或主题过滤往下看）", nodes.len() - max_items));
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
    for c in snap.components.values().filter(|c| frame.is_none() && c.region == region.id && c.kind == progress::KIND).take(max_items) {
        if let Ok(p) = serde_json::from_str::<progress::Progress>(&c.data) {
            out.push(format!("- 进度 {} {}", c.id, p.summary()));
        }
    }
    for c in snap.components.values().filter(|c| frame.is_none() && c.region == region.id && c.kind == relation_board::KIND).take(max_items) {
        if let Ok(b) = serde_json::from_str::<relation_board::RelationBoard>(&c.data) {
            out.push(format!("- 关系白板 {} {}", c.id, b.summary()));
        }
    }
    for c in snap.components.values().filter(|c| frame.is_none() && c.region == region.id && c.kind == sheet::KIND).take(max_items) {
        if let Ok(t) = serde_json::from_str::<sheet::Sheet>(&c.data) {
            out.push(format!("- 表格 {} {}", c.id, t.summary()));
        }
    }
    let today = crate::clock::today();
    for c in snap.components.values().filter(|c| frame.is_none() && c.region == region.id && c.kind == view::KIND).take(max_items) {
        if let Ok(v) = serde_json::from_str::<view::View>(&c.data) {
            let cards = view_rows::rows(snap, &v, settings, &today, &Default::default()).map_or(0, |r| r.len());
            out.push(format!("- 视图 {} {}", c.id, v.summary(cards)));
        }
    }
    out
}

/// 白板上的卡按主题成组：往 `out` 写每组一行，返回没进任何组的卡（按原来的顺序）。一张卡属于几个主题就算在第一个（id 小的）里。
/// 组摘要取主题卡正文的第一段，不进要点表（design/tokens.md 第 6 节）。
fn group_lines(snap: &Snapshot, nodes: &[Id], out: &mut Vec<String>) -> Vec<Id> {
    let mut members: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    let mut grouped: HashSet<Id> = HashSet::new();
    let mut edges: Vec<(Id, Id)> = snap.member_edges().filter(|(p, c)| nodes.contains(c) && snap.nodes.get(p).is_some_and(|t| t.kind == crate::commands::TOPIC_KIND && !t.status.retired())).collect();
    edges.sort();
    for (parent, child) in edges {
        if grouped.insert(child) {
            members.entry(parent).or_default().push(child);
        }
    }
    for (id, kids) in &members {
        let topic = &snap.nodes[id];
        let first = topic.body.split("\n\n").map(str::trim).find(|p| !p.is_empty()).unwrap_or("");
        out.push(format!("- 组 {id} 「{}」 {} 张：{}", topic.title, kids.len(), first.split_whitespace().collect::<Vec<_>>().join(" ")));
    }
    nodes.iter().filter(|n| !grouped.contains(n)).copied().collect()
}

/// 从模型已知的那份到现在的变化：去掉的行写 `- 行`，新增的写 `+ 行`（先去后加）。一样就是空的。
pub fn summary_delta(known: &[String], now: &[String]) -> Vec<String> {
    let removed = known.iter().filter(|l| !now.contains(l)).map(|l| format!("- {l}"));
    let added = now.iter().filter(|l| !known.contains(l)).map(|l| format!("+ {l}"));
    removed.chain(added).collect()
}

/// 选中的东西的内容：卡 = 标题行 + 正文；框 = 名字 + 里面卡的概要。已经不在快照里的 id 略过。
/// 软件里聊天附的选中（kb-ai picks.rs）和外部工具看到的选中（kb-bridge view.rs）都用这一份。
pub fn selected_lines(snap: &Snapshot, settings: &Settings, ids: &[Id]) -> Vec<String> {
    let mut out = Vec::new();
    for &id in ids {
        if let Some(r) = snap.regions.get(&id) {
            out.push(format!("选中的框「{}」（id {id}）：", r.name));
            out.extend(canvas_summary(snap, settings, Some(id), settings.summary.max_items).into_iter().skip(1));
        } else if let Some(n) = snap.instance(id).and_then(|i| snap.nodes.get(&i.node)) {
            out.push(format!("选中的卡「{}」（id {}）：", n.title, n.id));
            out.extend(n.body.lines().map(String::from));
        }
    }
    out
}

/// 按名字或 id 找白板、子白板再出概要；不指定就取最新建的那块白板（id 按时间递增）。
/// 用户正在看哪块只有软件知道，那一层在 kb-bridge view.rs。
pub fn board_summary(snap: &Snapshot, settings: &Settings, board: Option<&str>, max_items: usize) -> Result<String, String> {
    let found = match board {
        Some(key) => Some(find_board(snap, key).ok_or_else(|| format!("没有这块白板：{key}"))?),
        // 页面不是白板（design/views.md「页面」）：不指定时只在白板里挑。
        None => snap.regions.values().filter(|r| r.page.is_none()).map(|r| r.id).max(),
    };
    Ok(canvas_summary(snap, settings, found, max_items).join("
"))
}

/// 白板名 / 区域 id，或子白板的框实例 id / 标题。
fn find_board(snap: &Snapshot, key: &str) -> Option<Id> {
    if let Some(r) = snap.region_named(key) {
        return Some(r.id);
    }
    match key.parse::<Id>() {
        Ok(id) => snap.instance(id).map(|i| i.id),
        Err(_) => kb_domain::board::all(snap).into_iter().find(|(_, name)| name == key).map(|(id, _)| id),
    }
}
