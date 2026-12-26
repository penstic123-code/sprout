//! 活跃白板概要：区域内卡片的 id、标题、状态，以及它们之间的关系，跟着当时的快照走。
//! 条数上限是 settings 里的一个数；卡超出时按主题分组列（design/tokens.md 第 6 节），剩下没进组的卡超出的只说还有多少。区域里的进度组件、关系白板、视图各一行（kb-domain 各自的 summary）。
//! 每一项都是写法固定的一行，第一行写是哪块白板：AI 那边只发变化（design/tokens.md 第 1 节），按行比较、叠加（`summary_delta`）。

use std::collections::{BTreeMap, HashSet};

use kb_domain::{progress, relation_board, sheet, view, Id, Instance, RelationKind, RelationStatus, Snapshot};

use crate::{view_rows, Settings};

/// 概要的行（不带换行）。第一行只写是哪块白板、不含会变的数字：换没换白板就看它。
pub fn canvas_summary(snap: &Snapshot, settings: &Settings, canvas: Option<Id>, max_items: usize) -> Vec<String> {
    // `canvas` 是白板地址（kb-domain `board::space` 认）：区域，或框实例（子白板、独立地图）。子白板和地图只列框里面的卡（含更深层的）。
    let found = canvas.and_then(|id| match kb_domain::board::space(snap, id)?.0 {
        kb_domain::board::Space::Root(r) => Some((snap.regions.get(&r)?, None)),
        kb_domain::board::Space::Frame { region, frame } => Some((snap.regions.get(&region)?, Some(snap.instance(frame)?))),
    });
    let Some((region, frame)) = found else {
        return vec!["当前白板：没有活跃白板。".into()];
    };
    let inside = |i: &Instance| match frame {
        Some(f) => std::iter::successors(i.parent, |p| snap.instance(*p).and_then(|x| x.parent)).any(|p| p == f.id),
        // 没保留的演示板不在主白板上（kb-domain demo.rs `hidden`）：它和板里的卡不当这块白板的卡报给 AI。
        None => kb_domain::board::on_map(snap, i),
    };
    let mut seen: HashSet<Id> = HashSet::new();
    let nodes: Vec<Id> = snap.instances.iter().filter(|i| i.region == region.id && inside(i)).map(|i| i.node).filter(|n| seen.insert(*n)).collect();
    // 写板的工具 region 一律填白板地址（target.rs 认区域、子白板、地图的 id 或名字），直接写在第一行，模型不用另查。
    let head = match frame {
        Some(f) => {
            let title = |id: Id| snap.instance(id).and_then(|i| snap.nodes.get(&i.node)).map_or("", |n| n.title.as_str());
            // 在哪：地图里的子白板写地图名，主地图上的写区域名；整张地图 / 单张本身不写（它的区域是收集盒的架子，说了反而误导）。
            let at = match kb_domain::board::map_of(snap, f) {
                Some(m) if m == f.id => String::new(),
                Some(m) => format!("，在地图「{}」里", title(m)),
                None if kb_domain::board::whole(f) => String::new(),
                None => format!("，在白板「{}」里", region.name),
            };
            format!("当前{}：{}（id {}{at}；往这块写卡时 region 写 {}）", kb_domain::board::noun(snap, f.id), title(f.id), f.id, f.id)
        }
        None => format!("当前白板：{}（id {}；往这块写卡时 region 写「{}」）", region.name, region.id, region.name),
    };
    let mut out = vec![head, worlds_line(snap, settings), format!("共 {} 张卡。", nodes.len())];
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
            // 去掉第一行（当前白板）和全部白板那行：这里只要这块白板里有什么。
            out.extend(canvas_summary(snap, settings, Some(id), settings.summary.max_items).into_iter().skip(2));
        } else {
            // 显式拖进草稿的卡是节点 id，未上板的卡甚至没有实例。普通白板选中仍带实例定位。
            let inst = snap.instance(id);
            let node = inst.map_or(id, |i| i.node);
            let Some(n) = snap.nodes.get(&node).filter(|n| !n.status.retired()) else { continue };
            let at = inst.map(|i| format!("，实例 {}", i.id)).unwrap_or_default();
            out.push(format!("选中的卡「{}」（id {}{at}）：", n.title, n.id));
            out.extend(n.body.lines().map(String::from));
        }
    }
    out
}

/// 库里全部的白板、独立地图和子白板一行列出（和选白板的树同一份 `board::all`）：用户说"在新世界建"时 AI 知道它在哪、id 是几，
/// 不会建到眼前这块上。区域写名字（主白板的区域后面括号写主地图此刻的名字），地图和子白板写种类和 id；写板的工具 region 填名字或 id 都行。
fn worlds_line(snap: &Snapshot, settings: &Settings) -> String {
    let names: Vec<String> = kb_domain::board::all(snap)
        .into_iter()
        .map(|(id, name)| match snap.regions.get(&id) {
            Some(_) if name == settings.space.default_board => format!("「{name}」（{}）", kb_domain::board::main_name(snap)),
            Some(_) => format!("「{name}」"),
            None => format!("「{name}」（{} id {id}）", kb_domain::board::noun(snap, id)),
        })
        .collect();
    format!("全部白板：{}", names.join("、"))
}

/// 按白板地址（target.rs 认）找白板、子白板、地图再出概要；不指定就是主地图那块。
/// 用户正在看哪块只有软件知道，那一层在 kb-bridge view.rs。
pub fn board_summary(snap: &Snapshot, settings: &Settings, board: Option<&str>, max_items: usize) -> Result<String, String> {
    let space = match board {
        Some(key) => Some(crate::target::find(snap, settings, key)?.ok_or_else(|| format!("没有这块白板：{key}"))?),
        None => crate::target::main(snap, settings),
    };
    let id = space.map(|s| s.parent().unwrap_or(s.region()));
    Ok(canvas_summary(snap, settings, id, max_items).join("
"))
}

#[cfg(test)]
mod tests {
    use kb_domain::{Instance, Node, Snapshot, Status};

    use super::selected_lines;
    use crate::Settings;

    #[test]
    fn selected_lines_includes_node_and_instance_ids() {
        let mut snap = Snapshot::default();
        let node_id = kb_domain::Id(10);
        let inst_id = kb_domain::Id(20);
        snap.nodes.insert(node_id, Node { id: node_id, kind: kb_domain::node::NOTE.into(), status: Status::Draft, title: "测试卡".into(), body: "正文行".into(), aliases: vec![] });
        snap.instances.push(Instance { id: inst_id, node: node_id, region: kb_domain::Id(1), parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None });
        let settings = Settings::load(None).unwrap();
        let lines = selected_lines(&snap, &settings, &[inst_id]);
        assert_eq!(lines, vec![format!("选中的卡「测试卡」（id {node_id}，实例 {inst_id}）："), "正文行".to_string()]);
        snap.instances.clear();
        let direct = selected_lines(&snap, &settings, &[node_id, inst_id]);
        assert_eq!(direct, vec![format!("选中的卡「测试卡」（id {node_id}）："), "正文行".to_string()]);
        snap.nodes.get_mut(&node_id).unwrap().status = Status::Trashed { at: 1 };
        assert!(selected_lines(&snap, &settings, &[node_id]).is_empty());
    }
}
