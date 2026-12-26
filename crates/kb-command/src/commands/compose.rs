//! 命令 compose：一次建卡或收已有卡、按结构化阵型（树、流、网格、分框看板）排布、连语义关系，并找不重叠的落点放上白板；一次操作、一次撤销。

use std::collections::{HashMap, HashSet};

use kb_domain::{
    board::{self, Space},
    fold_all, prop, Change, Id, Instance, Node, Note, Relation, RelationKind, RelationStatus, Snapshot, Status,
};
use kb_layout::formation::{self, Item, Kind};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    command::*,
    commands::create::is_word,
    ids::new_id,
    notes::{node_id, note_of, tidy, with_relation},
    spot, target,
};

pub struct Compose;

#[derive(Deserialize)]
struct Args {
    region: Option<String>,
    parent: Option<String>,
    #[serde(default)]
    new_board: Option<bool>,
    frame_title: Option<String>,
    layout: Option<String>,
    cols: Option<usize>,
    cards: Vec<CardSpec>,
    #[serde(default)]
    edges: Option<Vec<EdgeSpec>>,
}

#[derive(Deserialize)]
struct CardSpec {
    key: Option<String>,
    node: Option<String>,
    title: Option<String>,
    body: Option<String>,
    kind: Option<String>,
    style: Option<String>,
    parent_key: Option<String>,
    group: Option<String>,
}

#[derive(Deserialize)]
struct EdgeSpec {
    from: String,
    to: String,
    #[serde(alias = "type")]
    kind: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayoutMode {
    Tree,
    TbTree,
    Flow,
    Columns,
    Grid,
}

impl LayoutMode {
    fn parse(s: &str) -> Result<Self, String> {
        match s {
            "tree" => Ok(Self::Tree),
            "tb_tree" => Ok(Self::TbTree),
            "flow" => Ok(Self::Flow),
            "columns" => Ok(Self::Columns),
            "grid" => Ok(Self::Grid),
            _ => Err(format!("不支持的 layout：{s}（可选：tree / tb_tree / flow / columns / grid）")),
        }
    }
}

struct ResolvedCard {
    node_id: Id,
    inst_id: Id,
    old_inst: Option<Instance>,
    style: Option<String>,
    size: [f64; 2],
    layout_parent: Option<Id>,
    parent_key: Option<String>,
    group: Option<String>,
    is_existing_frame: bool,
}

impl Command for Compose {
    fn name(&self) -> &'static str {
        "compose"
    }

    fn schema(&self) -> Value {
        let card = obj(
            "一张卡片（新建或引用已有卡）",
            &[
                ("key", string("本地引用键（如 k1），供 parent_key 和 edges 引用")),
                ("node", id("已有卡片 id 或标题；不写则新建草稿卡")),
                ("title", string("新建卡的标题，可省略")),
                ("body", string("新建卡的正文，可省略")),
                ("kind", string("新建卡的类型，默认 note")),
                ("style", string("实例样式覆盖（TOML 文本），可省略")),
                ("parent_key", id("树状阵型的父卡（本地 key 或已有卡 id / 标题），自动建立语义连线")),
                ("group", string("columns 阵型下的分组框标题")),
            ],
            &[],
        );
        let edge = obj(
            "卡片之间的语义连线",
            &[
                ("from", id("起点：本地 key 或已有卡 id / 标题")),
                ("to", id("终点：本地 key 或已有卡 id / 标题")),
                ("kind", string("语义关系名，默认取设置 default_type")),
            ],
            &["from", "to"],
        );
        obj(
            "把多张卡片（新建或已有）按结构化阵型一次摆上白板（树、流、网格或按 group 分框并列），自动量真实宽高、找无重叠空位并建立语义连线；整个操作可一次撤销。",
            &[
                ("region", id("目标白板（区域、子白板或地图的 id 或名字），不写放用户眼前那块")),
                ("parent", id("目标框的实例 id，不写放在根空间")),
                ("new_board", boolean("region 认不出时新建该名字的区域；只在用户明说要新白板时用")),
                ("frame_title", string("非空时新建一块子白板框把整组排布收进去，避免打乱原图")),
                ("layout", one_of("排布阵型：tree / tb_tree / flow / columns / grid；不写则自动判定", &["tree", "tb_tree", "flow", "columns", "grid"])),
                ("cols", integer("flow 或 grid 的列数，可省略")),
                ("cards", array("要排布的卡片列表（至少 1 张）", card)),
                ("edges", array("卡片之间的语义连线，可省略", edge)),
            ],
            &["cards"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.cards.is_empty() {
            return Err("cards 不能为空".into());
        }
        let mode = match a.layout.as_deref() {
            Some(l) => LayoutMode::parse(l)?,
            None => detect_layout(&a.cards),
        };
        let frame_title = a.frame_title.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let (space, mut changes) = resolve_space(cx, a.region.as_deref(), a.parent.as_deref(), a.new_board.unwrap_or(false))?;
        if cx.snap.regions.get(&space.region()).is_some_and(|r| r.page.is_some()) {
            return Err("页面上不放卡（用视图把卡显示在页面上）".into());
        }

        let mut room_snap = cx.snap.clone();
        changes.iter().for_each(|c| room_snap.apply(c));
        let mut work = room_snap.clone();

        // 1. 解析 / 新建卡节点，定位是否复用同板已有实例或收集盒架上实例。
        let mut key_to_idx: HashMap<String, usize> = HashMap::new();
        let mut node_to_idx: HashMap<Id, usize> = HashMap::new();
        let mut notes_state: HashMap<Id, (Option<Note>, Note)> = HashMap::new();
        let mut resolved: Vec<ResolvedCard> = Vec::with_capacity(a.cards.len());
        let mut moved_ids: HashSet<Id> = HashSet::new();
        let mut moved_in_space: Vec<[f64; 2]> = Vec::new();

        // 先解析全部已有 node 引用，避免新建卡的标题误撞后续卡的 node 查找。
        let existing_nodes: Vec<Option<Id>> = a
            .cards
            .iter()
            .map(|c| c.node.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| node_id(cx.snap, s)).transpose())
            .collect::<Result<Vec<_>, _>>()?;

        for (idx, (spec, existing_node)) in a.cards.into_iter().zip(existing_nodes).enumerate() {
            if let Some(k) = spec.key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                if key_to_idx.insert(k.to_string(), idx).is_some() {
                    return Err(format!("重复的卡片 key：{k}"));
                }
            }
            let node_id = match existing_node {
                Some(id) => id,
                None => {
                    let kind = spec.kind.as_deref().map(str::trim).filter(|k| !k.is_empty()).unwrap_or(kb_domain::node::NOTE);
                    if !is_word(kind) {
                        return Err("类型只能是字母数字下划线".into());
                    }
                    let id = new_id();
                    let node = Node {
                        id,
                        kind: kind.into(),
                        status: Status::Draft,
                        title: spec.title.unwrap_or_default(),
                        body: spec.body.unwrap_or_default(),
                        aliases: vec![],
                    };
                    let mut props = kb_domain::Props::new();
                    if let Some(sid) = cx.ctx.session.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                        prop::set(&mut props, "chat_session", Some(prop::text_raw(sid)));
                    }
                    let note = Note { node, relations: vec![], props };
                    work.apply(&Change::Note { before: None, after: Some(note.clone()) });
                    notes_state.insert(id, (None, note));
                    id
                }
            };
            if node_to_idx.insert(node_id, idx).is_some() {
                return Err("同一张卡不能在 cards 里重复出现".into());
            }

            let old_inst = board_instance(cx.snap, node_id, space).or_else(|| board::shelved_card(cx.snap, node_id)).cloned();
            let inst_id = match &old_inst {
                Some(old) => {
                    moved_ids.insert(old.id);
                    if old.region == space.region() && old.parent == space.parent() {
                        moved_in_space.push(old.pos);
                    }
                    old.id
                }
                None => new_id(),
            };
            let style = spec.style.or_else(|| old_inst.as_ref().and_then(|o| o.style.clone()));
            let is_existing_frame = old_inst.as_ref().is_some_and(|o| board::is_frame(&work, o));
            resolved.push(ResolvedCard {
                node_id,
                inst_id,
                old_inst,
                style,
                size: [0.0; 2],
                layout_parent: None,
                parent_key: spec.parent_key.and_then(|p| {
                    let t = p.trim();
                    (!t.is_empty()).then(|| t.to_string())
                }),
                group: spec.group,
                is_existing_frame,
            });
        }

        // 从 room_snap 移出待重排的已有实例，免得它们旧位置挡住新落点。
        room_snap.instances.retain(|i| !moved_ids.contains(&i.id));

        // 2. 解析 parent_key 与 edges，建立语义关系并写入 work（链接数与样式会影响量卡大小）。
        let mut parent_edges: Vec<(Id, Id)> = Vec::new();
        for idx in 0..resolved.len() {
            let Some(pk) = resolved[idx].parent_key.clone() else { continue };
            let (p_node, p_inst) = if let Some(&p_idx) = key_to_idx.get(&pk) {
                (resolved[p_idx].node_id, Some(resolved[p_idx].inst_id))
            } else {
                let p_node = node_id(&work, &pk)?;
                (p_node, node_to_idx.get(&p_node).map(|&p_idx| resolved[p_idx].inst_id))
            };
            resolved[idx].layout_parent = p_inst.filter(|&pid| pid != resolved[idx].inst_id);
            parent_edges.push((p_node, resolved[idx].node_id));
        }

        let mut explicit_pairs: HashSet<(Id, Id)> = HashSet::new();
        for e in a.edges.unwrap_or_default() {
            let from = resolve_ref(&e.from, &key_to_idx, &resolved, &work)?;
            let to = resolve_ref(&e.to, &key_to_idx, &resolved, &work)?;
            let ty = e.kind.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(cx.settings.relations.default_type.as_str());
            if ty == "child" {
                return Err("compose 的 edges 只连语义关系；包含关系请用 frame_title 或 group 分框".into());
            }
            if !is_word(ty) {
                return Err("关系类型只能是字母数字下划线".into());
            }
            if from == to {
                continue;
            }
            explicit_pairs.insert((from, to));
            add_semantic_relation(&work, &mut notes_state, from, to, ty);
        }

        let default_rel = cx.settings.relations.default_type.clone();
        for (p_node, c_node) in parent_edges {
            if p_node != c_node && !explicit_pairs.contains(&(p_node, c_node)) {
                add_semantic_relation(&work, &mut notes_state, p_node, c_node, &default_rel);
            }
        }

        for (before, after) in notes_state.values() {
            let tidied = tidy(after.clone());
            if before.as_ref() != Some(&tidied) {
                work.apply(&Change::Note { before: before.clone(), after: Some(tidied) });
            }
        }

        // 3. 把临时实例（含 style）放进 work，量出每张卡的真实宽高。
        let pre_spaces = cx.geo().spaces(&work);
        for c in &resolved {
            if c.is_existing_frame {
                continue;
            }
            let tmp = Instance {
                id: c.inst_id,
                node: c.node_id,
                region: space.region(),
                parent: space.parent(),
                pos: [0.0; 2],
                size: c.old_inst.as_ref().and_then(|o| o.size),
                style: c.style.clone(),
                pad: c.old_inst.as_ref().and_then(|o| o.pad),
                z: c.old_inst.as_ref().and_then(|o| o.z),
            };
            work.apply(&Change::Instance { before: work.instance(c.inst_id).cloned(), after: Some(tmp) });
        }
        let ruler = cx.geo().ruler(&work);
        for c in &mut resolved {
            c.size = if c.is_existing_frame {
                pre_spaces.size(c.inst_id)
            } else {
                let inst = work.instance(c.inst_id).expect("刚写入 work");
                ruler.card(inst)
            };
        }

        let near = target::near(cx, space).or_else(|| mean_pos(&moved_in_space));
        let pad = cx.geo().pad;
        let col_gap = pad * cx.settings.space.pads[1];
        let edge_gap = col_gap + pad * 0.5;
        let mut created_frames: Vec<Id> = Vec::new();
        let mut frame_notes: Vec<(Node, Instance)> = Vec::new();
        let mut card_placements: Vec<(usize, Option<Id>, [f64; 2])> = Vec::with_capacity(resolved.len());
        let room_moves: Vec<(Id, [f64; 2])>;

        if mode == LayoutMode::Columns {
            // 4a. columns 分组框布局。
            let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
            for (idx, c) in resolved.iter().enumerate() {
                let title = c.group.as_deref().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("未分组");
                if let Some((_, members)) = groups.iter_mut().find(|(t, _)| t == title) {
                    members.push(idx);
                } else {
                    groups.push((title.to_string(), vec![idx]));
                }
            }

            let outer_frame_id = frame_title.as_ref().map(|_| new_id());
            let outer_node_id = frame_title.as_ref().map(|_| new_id());
            let group_parent = outer_frame_id.or_else(|| space.parent());

            let tints = &cx.settings.space.tints;
            let mut group_meta: Vec<(Id, Node, Option<String>, Vec<(usize, [f64; 2])>)> = Vec::with_capacity(groups.len());
            for (g_idx, (title, members)) in groups.into_iter().enumerate() {
                let col_items: Vec<(Id, [f64; 2])> = members.iter().map(|&i| (resolved[i].inst_id, resolved[i].size)).collect();
                let col_out = formation::stack_column(&col_items, pad);
                let g_node_id = new_id();
                let g_frame_id = new_id();
                let g_node = Node { id: g_node_id, kind: board::KIND.into(), status: Status::Draft, title, body: String::new(), aliases: vec![] };
                let g_style = if tints.is_empty() { None } else { Some(format!("tint = \"{}\"", tints[g_idx % tints.len()])) };
                let g_inst = Instance {
                    id: g_frame_id,
                    node: g_node_id,
                    region: space.region(),
                    parent: group_parent,
                    pos: [0.0, 0.0],
                    size: None,
                    style: g_style.clone(),
                    pad: None,
                    z: None,
                };
                work.apply(&Change::Note { before: None, after: Some(Note { node: g_node.clone(), relations: vec![], props: vec![] }) });
                work.apply(&Change::Instance { before: None, after: Some(g_inst) });
                let mut placed_members = Vec::with_capacity(members.len());
                for (&card_idx, &(_, pos)) in members.iter().zip(&col_out.positions) {
                    let c = &resolved[card_idx];
                    let prev = work.instance(c.inst_id).cloned();
                    work.apply(&Change::Instance {
                        before: prev.clone(),
                        after: Some(Instance {
                            id: c.inst_id,
                            node: c.node_id,
                            region: space.region(),
                            parent: Some(g_frame_id),
                            pos,
                            size: prev.as_ref().and_then(|p| p.size),
                            style: c.style.clone(),
                            pad: prev.as_ref().and_then(|p| p.pad),
                            z: prev.as_ref().and_then(|p| p.z),
                        }),
                    });
                    placed_members.push((card_idx, pos));
                }
                group_meta.push((g_frame_id, g_node, g_style, placed_members));
            }

            let spaces_cols = cx.geo().spaces(&work);
            let frame_boxes: Vec<(Id, [f64; 2])> = group_meta.iter().map(|(fid, _, _, _)| (*fid, spaces_cols.size(*fid))).collect();
            let mut cols_out = formation::align_columns_top(&frame_boxes, col_gap);

            if let (Some(outer_fid), Some(outer_nid), Some(outer_title)) = (outer_frame_id, outer_node_id, frame_title) {
                for ((g_fid, _, _, _), &(_, g_pos)) in group_meta.iter().zip(&cols_out.positions) {
                    if let Some(prev) = work.instance(*g_fid).cloned() {
                        work.apply(&Change::Instance { before: Some(prev.clone()), after: Some(Instance { pos: g_pos, ..prev }) });
                    }
                }
                let outer_node = Node { id: outer_nid, kind: board::KIND.into(), status: Status::Draft, title: outer_title, body: String::new(), aliases: vec![] };
                let outer_inst = Instance { id: outer_fid, node: outer_nid, region: space.region(), parent: space.parent(), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None };
                work.apply(&Change::Note { before: None, after: Some(Note { node: outer_node.clone(), relations: vec![], props: vec![] }) });
                work.apply(&Change::Instance { before: None, after: Some(outer_inst.clone()) });
                let outer_size = cx.geo().spaces(&work).size(outer_fid);
                let got = spot::room_in(&room_snap, cx.geo(), space.region(), space.parent(), near, outer_size, &cx.busy());
                room_moves = got.moves;

                created_frames.push(outer_fid);
                frame_notes.push((outer_node, Instance { pos: got.pos, ..outer_inst }));
                for (g_fid, g_node, g_style, members) in group_meta {
                    let g_pos = cols_out.positions.iter().find(|p| p.0 == g_fid).expect("align_columns_top 含每列").1;
                    created_frames.push(g_fid);
                    let g_node_id = g_node.id;
                    frame_notes.push((
                        g_node,
                        Instance { id: g_fid, node: g_node_id, region: space.region(), parent: Some(outer_fid), pos: g_pos, size: None, style: g_style, pad: None, z: None },
                    ));
                    for (card_idx, pos) in members {
                        card_placements.push((card_idx, Some(g_fid), pos));
                    }
                }
            } else {
                let got = spot::room_in(&room_snap, cx.geo(), space.region(), space.parent(), near, cols_out.size, &cx.busy());
                room_moves = got.moves;
                formation::shift(&mut cols_out, got.pos);
                for (g_fid, g_node, g_style, members) in group_meta {
                    let g_pos = cols_out.positions.iter().find(|p| p.0 == g_fid).expect("align_columns_top 含每列").1;
                    created_frames.push(g_fid);
                    let g_node_id = g_node.id;
                    frame_notes.push((
                        g_node,
                        Instance { id: g_fid, node: g_node_id, region: space.region(), parent: space.parent(), pos: g_pos, size: None, style: g_style, pad: None, z: None },
                    ));
                    for (card_idx, pos) in members {
                        card_placements.push((card_idx, Some(g_fid), pos));
                    }
                }
            }
        } else {
            // 4b. TreeLr / TreeTb / Flow / Grid 阵型。
            let cols = a.cols.map(|c| c.max(1));
            let kind = match mode {
                LayoutMode::Tree => Kind::TreeLr,
                LayoutMode::TbTree => Kind::TreeTb,
                LayoutMode::Flow => Kind::Flow { cols },
                LayoutMode::Grid => Kind::Grid { cols },
                LayoutMode::Columns => unreachable!(),
            };
            let gap = match kind {
                Kind::Grid { .. } => [pad, pad],
                Kind::TreeTb => [pad, edge_gap],
                _ => [edge_gap, pad],
            };
            let items: Vec<Item> = resolved.iter().map(|c| Item { id: c.inst_id, size: c.size, parent: c.layout_parent }).collect();
            let mut out = formation::run(kind, &items, gap);

            if let Some(outer_title) = frame_title {
                let outer_fid = new_id();
                let outer_nid = new_id();
                let outer_node = Node { id: outer_nid, kind: board::KIND.into(), status: Status::Draft, title: outer_title, body: String::new(), aliases: vec![] };
                let outer_inst = Instance { id: outer_fid, node: outer_nid, region: space.region(), parent: space.parent(), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None };
                work.apply(&Change::Note { before: None, after: Some(Note { node: outer_node.clone(), relations: vec![], props: vec![] }) });
                work.apply(&Change::Instance { before: None, after: Some(outer_inst.clone()) });
                for (card_idx, (_, pos)) in out.positions.iter().enumerate() {
                    let c = &resolved[card_idx];
                    let prev = work.instance(c.inst_id).cloned();
                    work.apply(&Change::Instance {
                        before: prev.clone(),
                        after: Some(Instance {
                            id: c.inst_id,
                            node: c.node_id,
                            region: space.region(),
                            parent: Some(outer_fid),
                            pos: *pos,
                            size: prev.as_ref().and_then(|p| p.size),
                            style: c.style.clone(),
                            pad: prev.as_ref().and_then(|p| p.pad),
                            z: prev.as_ref().and_then(|p| p.z),
                        }),
                    });
                    card_placements.push((card_idx, Some(outer_fid), *pos));
                }
                let outer_size = cx.geo().spaces(&work).size(outer_fid);
                let got = spot::room_in(&room_snap, cx.geo(), space.region(), space.parent(), near, outer_size, &cx.busy());
                room_moves = got.moves;
                created_frames.push(outer_fid);
                frame_notes.push((outer_node, Instance { pos: got.pos, ..outer_inst }));
            } else {
                let got = spot::room_in(&room_snap, cx.geo(), space.region(), space.parent(), near, out.size, &cx.busy());
                room_moves = got.moves;
                formation::shift(&mut out, got.pos);
                for (card_idx, (_, pos)) in out.positions.into_iter().enumerate() {
                    card_placements.push((card_idx, space.parent(), pos));
                }
            }
        }

        // 5. 组装一次写入的原子改动：新建与改后的笔记、框、卡片实例、让位移动。
        for (before, after) in notes_state.into_values() {
            let tidied = tidy(after);
            if before.as_ref() != Some(&tidied) {
                changes.push(Change::Note { before, after: Some(tidied) });
            }
        }
        for (f_node, f_inst) in frame_notes {
            changes.push(Change::Note { before: None, after: Some(Note { node: f_node, relations: vec![], props: vec![] }) });
            changes.push(Change::Instance { before: None, after: Some(f_inst) });
        }
        for (card_idx, target_parent, pos) in card_placements {
            let c = &resolved[card_idx];
            match &c.old_inst {
                Some(old) => {
                    let after = Instance {
                        region: space.region(),
                        parent: target_parent,
                        pos,
                        style: c.style.clone(),
                        ..old.clone()
                    };
                    changes.extend(super::move_::relocate(cx.snap, old, after));
                }
                None => {
                    let inst = Instance { id: c.inst_id, node: c.node_id, region: space.region(), parent: target_parent, pos, size: None, style: c.style.clone(), pad: None, z: None };
                    changes.push(Change::Instance { before: None, after: Some(inst) });
                }
            }
        }
        changes.extend(spot::moved(&room_snap, &room_moves));

        let card_ids: Vec<Id> = resolved.iter().map(|c| c.node_id).collect();
        let inst_ids: Vec<Id> = resolved.iter().map(|c| c.inst_id).collect();
        Ok(Plan::write(
            fold_all(changes),
            json!({ "cards": card_ids, "instances": inst_ids, "frames": created_frames, "region": space.region() }),
        ))
    }
}

fn detect_layout(cards: &[CardSpec]) -> LayoutMode {
    if cards.iter().any(|c| c.group.as_deref().is_some_and(|g| !g.trim().is_empty())) {
        LayoutMode::Columns
    } else if cards.iter().any(|c| c.parent_key.as_deref().is_some_and(|p| !p.trim().is_empty())) {
        LayoutMode::Tree
    } else {
        LayoutMode::Grid
    }
}

fn resolve_space(cx: &Cx, region: Option<&str>, parent: Option<&str>, new_board: bool) -> Result<(Space, Vec<Change>), String> {
    match (new_board, region) {
        (true, Some(name)) if parent.is_none() && target::find(cx.snap, cx.settings, name)?.is_none() => {
            let r = target::new_region(cx, name);
            Ok((Space::Root(r.id), vec![Change::Region { before: None, after: Some(r) }]))
        }
        _ => target::space(cx, region, parent),
    }
}

fn resolve_ref(raw: &str, keys: &HashMap<String, usize>, cards: &[ResolvedCard], work: &Snapshot) -> Result<Id, String> {
    if let Some(&idx) = keys.get(raw.trim()) {
        return Ok(cards[idx].node_id);
    }
    node_id(work, raw)
}

fn add_semantic_relation(work: &Snapshot, state: &mut HashMap<Id, (Option<Note>, Note)>, from: Id, to: Id, ty: &str) {
    let kind = RelationKind::Semantic(ty.to_string());
    let entry = state.entry(from).or_insert_with(|| {
        let orig = note_of(work, from);
        (Some(orig.clone()), orig)
    });
    let note = &mut entry.1;
    match note.relations.iter_mut().find(|r| r.same_edge(from, to, &kind)) {
        Some(r) => r.status = RelationStatus::Confirmed,
        None => *note = with_relation(note.clone(), Relation::new(from, to, kind)),
    }
}

fn board_instance<'a>(snap: &'a Snapshot, node: Id, space: Space) -> Option<&'a Instance> {
    let space_map = space.parent().and_then(|f| snap.instance(f)).and_then(|i| board::map_of(snap, i));
    let mut matches: Vec<&Instance> = snap
        .instances
        .iter()
        .filter(|i| i.node == node)
        .filter(|i| !space.parent().is_some_and(|p| kb_layout::space::ancestors(snap, p).any(|a| a.id == i.id)))
        .filter(|i| match space_map {
            Some(m) => board::map_of(snap, i) == Some(m),
            None if space.region() == kb_domain::shelf::ID => space.parent().is_some_and(|f| kb_layout::space::ancestors(snap, i.id).any(|a| a.id == f)),
            None => i.region == space.region(),
        })
        .collect();
    matches.sort_by_key(|i| (!(i.region == space.region() && i.parent == space.parent()), i.id));
    matches.into_iter().next()
}

fn mean_pos(pts: &[[f64; 2]]) -> Option<[f64; 2]> {
    (!pts.is_empty()).then(|| [0, 1].map(|a| pts.iter().map(|p| p[a]).sum::<f64>() / pts.len() as f64))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{Actor, Id, Snapshot};
    use kb_layout::place::Rect;
    use serde_json::{json, Value};

    use crate::{commands::tests::MemStore, tool_call, Ctx, Engine, Settings};

    fn engine_with_measure() -> (Arc<MemStore>, Engine) {
        let store = Arc::new(MemStore::default());
        let engine = Engine::new(store.clone(), Settings::load(None).unwrap());
        engine.set_measure(Arc::new(|snap| {
            let lens: std::collections::HashMap<Id, usize> = snap.nodes.iter().map(|(&id, n)| (id, n.body.chars().count())).collect();
            Some(Box::new(move |_inst, node| {
                let extra = (*lens.get(&node.id).unwrap_or(&0) as f64) * 2.0;
                [220.0 + (extra.min(80.0)), 100.0 + extra]
            }))
        }));
        (store, engine)
    }

    fn no_overlap(snap: &Snapshot, engine: &Engine, inst_ids: &[Id], min_gap: f64) {
        let spaces = engine.geo().spaces(snap);
        let rects: Vec<Rect> = inst_ids
            .iter()
            .map(|&id| {
                let i = snap.instance(id).unwrap();
                Rect { c: i.pos, s: spaces.size(id) }
            })
            .collect();
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                assert!(!rects[i].overlaps(&rects[j], min_gap - 1e-6), "实例 {i} 和 {j} 重叠: {:?} vs {:?}", rects[i], rects[j]);
            }
        }
    }

    fn id_list(v: &Value, key: &str) -> Vec<Id> {
        v[key].as_array().unwrap().iter().map(|x| x.as_str().unwrap().parse().unwrap()).collect()
    }

    #[test]
    fn compose_tree_and_tb_tree_with_relations_and_undo_redo() {
        let (_store, e) = engine_with_measure();
        let ctx = Ctx::new(Actor::Ai);
        let user = Ctx::new(Actor::User);

        let res = e
            .exec(
                "compose",
                json!({
                    "cards": [
                        { "key": "root", "title": "核心概念", "body": "总纲" },
                        { "key": "a", "title": "分支一", "body": "说明很长一段文字让卡片更高", "parent_key": "root" },
                        { "key": "b", "title": "分支二", "body": "短", "parent_key": "root" },
                        { "key": "a1", "title": "叶子", "parent_key": "a" }
                    ],
                    "edges": [{ "from": "a", "to": "b", "kind": "contrasts" }]
                }),
                &ctx,
            )
            .unwrap();
        let snap = e.store().snapshot();
        let cards = id_list(&res, "cards");
        let insts = id_list(&res, "instances");
        assert_eq!(cards.len(), 4);
        assert!(id_list(&res, "frames").is_empty());
        no_overlap(&snap, &e, &insts, 1.0);

        let pos = |i: usize| snap.instance(insts[i]).unwrap().pos;
        // 默认因含 parent_key 判成横向树 tree：root 在左，a/b 同列在中间，a1 在右。
        assert!(pos(0)[0] < pos(1)[0] && pos(1)[0] < pos(3)[0]);
        assert!((pos(1)[0] - pos(2)[0]).abs() < 1e-6);
        assert!(pos(1)[1] < pos(2)[1]);
        // parent_key 自动建默认语义关系，且显式 edges 建 contrasts 关系（不建 Contains 关系）。
        assert!(snap.relations.iter().any(|r| r.from == cards[0] && r.to == cards[1] && matches!(r.kind, kb_domain::RelationKind::Semantic(_))));
        assert!(snap.relations.iter().any(|r| r.from == cards[1] && r.to == cards[2] && r.kind == kb_domain::RelationKind::Semantic("contrasts".into())));
        assert!(!snap.relations.iter().any(|r| r.kind == kb_domain::RelationKind::Contains));

        // 单步撤销整个 compose。
        let op = res["op"].as_str().unwrap();
        e.exec("undo", json!({ "ops": [op] }), &user).unwrap();
        let undone = e.store().snapshot();
        assert!(undone.nodes.is_empty());
        assert!(undone.instances.is_empty());

        // 重做恢复全部卡、实例和关系。
        e.exec("redo", json!({ "ops": [op] }), &user).unwrap();
        let redone = e.store().snapshot();
        assert_eq!(redone.nodes.len(), 4);
        assert_eq!(redone.instances.len(), 4);

        // tb_tree：从上往下生长。
        let tb = e
            .exec(
                "compose",
                json!({
                    "layout": "tb_tree",
                    "cards": [
                        { "key": "r", "title": "总览" },
                        { "key": "c1", "title": "子一", "parent_key": "r" },
                        { "key": "c2", "title": "子二", "parent_key": "r" }
                    ]
                }),
                &ctx,
            )
            .unwrap();
        let s2 = e.store().snapshot();
        let tb_insts = id_list(&tb, "instances");
        no_overlap(&s2, &e, &tb_insts, 1.0);
        let p_r = s2.instance(tb_insts[0]).unwrap().pos;
        let p_c1 = s2.instance(tb_insts[1]).unwrap().pos;
        let p_c2 = s2.instance(tb_insts[2]).unwrap().pos;
        assert!(p_r[1] < p_c1[1]);
        assert!((p_c1[1] - p_c2[1]).abs() < 1e-6);
        assert!(p_c1[0] < p_c2[0]);
    }

    #[test]
    fn compose_columns_tints_top_aligned_and_frame_wrapper() {
        let (_store, e) = engine_with_measure();
        let ctx = Ctx::new(Actor::Ai);

        let res = e
            .exec(
                "compose",
                json!({
                    "frame_title": "方案对比看板",
                    "cards": [
                        { "title": "优点1", "body": "高吞吐量与低延迟处理能力", "group": "方案 A" },
                        { "title": "优点2", "body": "生态丰富", "group": "方案 A" },
                        { "title": "缺点1", "body": "需要较多内存", "group": "方案 B" }
                    ]
                }),
                &ctx,
            )
            .unwrap();

        let snap = e.store().snapshot();
        let frames = id_list(&res, "frames");
        // 外框 + 两个分列子白板框。
        assert_eq!(frames.len(), 3);
        let outer = frames[0];
        let g1 = frames[1];
        let g2 = frames[2];
        assert_eq!(snap.nodes[&snap.instance(outer).unwrap().node].title, "方案对比看板");
        assert_eq!(snap.nodes[&snap.instance(g1).unwrap().node].title, "方案 A");
        assert_eq!(snap.nodes[&snap.instance(g2).unwrap().node].title, "方案 B");
        assert_eq!(snap.instance(g1).unwrap().parent, Some(outer));
        assert_eq!(snap.instance(g2).unwrap().parent, Some(outer));

        // 自动轮换 tint 色。
        let tints = &e.settings().space.tints;
        assert_eq!(snap.instance(g1).unwrap().style.as_deref(), Some(format!("tint = \"{}\"", tints[0]).as_str()));
        assert_eq!(snap.instance(g2).unwrap().style.as_deref(), Some(format!("tint = \"{}\"", tints[1]).as_str()));

        // 分列框顶边对齐、横向无重叠，列内卡片纵向无重叠。
        let spaces = e.geo().spaces(&snap);
        let (f1, f2) = (snap.instance(g1).unwrap(), snap.instance(g2).unwrap());
        let (s1, s2) = (spaces.size(g1), spaces.size(g2));
        let top1 = f1.pos[1] - s1[1] / 2.0;
        let top2 = f2.pos[1] - s2[1] / 2.0;
        assert!((top1 - top2).abs() < 1e-6, "列框顶边应对齐: {top1} vs {top2}");
        no_overlap(&snap, &e, &[g1, g2], 1.0);
        let insts = id_list(&res, "instances");
        assert_eq!(snap.instance(insts[0]).unwrap().parent, Some(g1));
        assert_eq!(snap.instance(insts[1]).unwrap().parent, Some(g1));
        assert_eq!(snap.instance(insts[2]).unwrap().parent, Some(g2));
        no_overlap(&snap, &e, &insts[..2], 1.0);
    }

    #[test]
    fn compose_flow_grid_short_id_decode_and_relocate_existing() {
        let (_store, e) = engine_with_measure();
        let ctx = Ctx::new(Actor::Ai);

        // 先通过 tool_call 建一张卡拿到短编号 #n。
        let t1 = tool_call(&e, "create", json!({ "title": "旧卡甲" }), &ctx).unwrap();
        let short1 = t1.text.lines().find_map(|l| l.strip_prefix("id: ")).unwrap().to_string();
        assert!(short1.starts_with('#'));

        // 先放进主白板，再通过 compose 传已有 node=#n 分组收进子框。
        let board_name = e.settings().space.default_board.clone();
        e.exec("place", json!({ "node": "旧卡甲", "region": board_name, "pos": [0.0, 0.0] }), &ctx).unwrap();

        let flow = tool_call(
            &e,
            "compose",
            json!({
                "layout": "flow",
                "cols": 2,
                "cards": [
                    { "key": "k1", "node": short1 },
                    { "key": "k2", "title": "步骤二" },
                    { "key": "k3", "title": "步骤三" }
                ],
                "edges": [
                    { "from": short1, "to": "k2", "kind": "next" },
                    { "from": "k2", "to": "k3" }
                ]
            }),
            &ctx,
        )
        .unwrap();
        let snap = e.store().snapshot();
        let cards = id_list(&flow.raw, "cards");
        let insts = id_list(&flow.raw, "instances");
        assert_eq!(cards[0].to_string(), t1.raw["id"].as_str().unwrap());
        // 已有卡复用原实例，不在主板留两份。
        assert_eq!(snap.instances.iter().filter(|i| i.node == cards[0]).count(), 1);
        no_overlap(&snap, &e, &insts, 1.0);
        // 第 3 张在第 2 行，且左缘与第 1 张对齐。
        let p0 = snap.instance(insts[0]).unwrap().pos;
        let p2 = snap.instance(insts[2]).unwrap().pos;
        assert!(p2[1] > p0[1]);
        assert!(snap.relations.iter().any(|r| r.from == cards[0] && r.to == cards[1] && r.kind == kb_domain::RelationKind::Semantic("next".into())));

        // grid + new_board。
        let grid = e
            .exec(
                "compose",
                json!({
                    "region": "灵感分区",
                    "new_board": true,
                    "layout": "grid",
                    "cols": 2,
                    "cards": [{ "title": "一" }, { "title": "二" }, { "title": "三" }]
                }),
                &ctx,
            )
            .unwrap();
        let s2 = e.store().snapshot();
        assert!(s2.region_named("灵感分区").is_some());
        no_overlap(&s2, &e, &id_list(&grid, "instances"), 1.0);
    }

    #[test]
    fn compose_columns_without_outer_frame_uses_default_group_and_avoids_neighbors() {
        let (_store, e) = engine_with_measure();
        let ctx = Ctx::new(Actor::Ai);
        let board_name = e.settings().space.default_board.clone();

        // 在中心先摆一张卡，验证 compose 自动避开它、不重叠。
        let n0: Id = e.exec("create", json!({ "title": "已有中心卡" }), &ctx).unwrap()["id"].as_str().unwrap().parse().unwrap();
        let existing_inst: Id = e.exec("place", json!({ "node": n0, "region": board_name, "pos": [0.0, 0.0] }), &ctx).unwrap()["instance"].as_str().unwrap().parse().unwrap();

        let res = e
            .exec(
                "compose",
                json!({
                    "layout": "columns",
                    "cards": [
                        { "title": "分组卡1", "group": "第一栏" },
                        { "title": "未指定分组卡" }
                    ]
                }),
                &ctx,
            )
            .unwrap();
        let snap = e.store().snapshot();
        let frames = id_list(&res, "frames");
        assert_eq!(frames.len(), 2);
        assert_eq!(snap.nodes[&snap.instance(frames[0]).unwrap().node].title, "第一栏");
        assert_eq!(snap.nodes[&snap.instance(frames[1]).unwrap().node].title, "未分组");
        no_overlap(&snap, &e, &[existing_inst, frames[0], frames[1]], 1.0);
    }

    #[test]
    fn compose_records_chat_session_for_new_cards_only() {
        let (_store, e) = engine_with_measure();
        let existing_ctx = Ctx::new(Actor::User);
        let existing_id: Id = e.exec("create", json!({ "title": "旧卡" }), &existing_ctx).unwrap()["id"].as_str().unwrap().parse().unwrap();

        let ai_ctx = Ctx { session: Some("01ARZ3NDEKTSV4RRFFQ69G5FAV".into()), ..Ctx::new(Actor::Ai) };
        let res = e
            .exec(
                "compose",
                json!({
                    "frame_title": "外框",
                    "cards": [
                        { "node": existing_id.to_string() },
                        { "title": "新卡" }
                    ]
                }),
                &ai_ctx,
            )
            .unwrap();
        let snap = e.store().snapshot();
        let cards = id_list(&res, "cards");
        let frames = id_list(&res, "frames");
        assert!(snap.props.get(&cards[0]).and_then(|p| kb_domain::prop::get(p, "chat_session")).is_none());
        assert_eq!(kb_domain::prop::get(&snap.props[&cards[1]], "chat_session"), Some(" 01ARZ3NDEKTSV4RRFFQ69G5FAV"));
        let frame_node = snap.instance(frames[0]).unwrap().node;
        assert!(snap.props.get(&frame_node).and_then(|p| kb_domain::prop::get(p, "chat_session")).is_none());
    }
}
