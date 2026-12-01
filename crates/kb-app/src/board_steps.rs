//! 白板操作的步骤拼装：界面动作 → 命令层 `batch` 的 steps（纯函数，不碰库、不碰线程）。命令线程（ops.rs）发请求时拼，
//! 界面线程画拖动预览时也要同一份规则（`lifted`）。ops.rs 不再长出步骤 JSON（check-rules R20）。

use std::path::PathBuf;

use kb_domain::{board::Space, Id, Instance, Snapshot};
use serde_json::{json, Value};

/// 工具条"白板"新建的子白板的默认名字。
const NEW_FRAME: &str = "新白板";

/// 浮条的一下 → 每个实例一步 style（覆盖没变的不写），和解析不了、没改的实例个数。
/// 合并放在这里而不是 style 命令里：命令层只存文本、不认识主题的覆盖格式。
/// style 命令写的是整份覆盖（文本 + 留白档）：留白档原样带上。
pub fn restyle_steps(snap: &Snapshot, ids: &std::collections::HashSet<Id>, edit: &kb_theme::PatchEdit) -> (Vec<Value>, usize) {
    let mut skipped = 0;
    let steps = snap
        .instances
        .iter()
        .filter(|i| ids.contains(&i.id))
        .filter_map(|i| {
            edit.apply(i.style.as_deref()).map_or_else(
                |e| {
                    eprintln!("实例 {:?} 的样式覆盖解析不了，浮条没改它：{e}", i.id);
                    skipped += 1;
                    None
                },
                |style| (style != i.style).then(|| json!({ "name": "style", "args": { "target": i.id, "style": style, "pad": i.pad } })),
            )
        })
        .collect();
    (steps, skipped)
}

/// 准备放上白板的一个附件条目（命令线程读完文件后交给 `attach_steps` 拼 batch 步骤）。
pub enum AttachItem {
    Media { file: PathBuf, size: [f64; 2] },
    Note { title: String, body: String, kind: Option<&'static str>, width: f64 },
    Sheet { title: String, headers: Vec<String>, rows: Vec<Vec<String>>, width: f64 },
    /// 过了导入管线的一张卡（`kb_import::bring`）：先交它的步骤（新建、补来源记录；库里原样已有的没有步骤），再摆上来。
    Card { steps: Vec<Value>, node: Id, width: f64 },
}

/// 放文件的那批步骤：落点先换算进鼠标下的框 into（和拖动松手同一份几何，kb-layout `space.rs`），
/// 在那个空间里从落点起往右排，前后两个之间空 `[space] pad`。根空间里按落点所在的区域放（同建卡）。
pub fn attach_steps(snap: &Snapshot, geometry: kb_layout::space::Geometry, items: &[AttachItem], at: [f64; 2], here: Option<Id>, into: Option<Id>) -> Vec<Value> {
    let spaces = kb_layout::space::Spaces::of(snap, geometry);
    let start = spaces.convert(here, into, at);
    let mut x = start[0];
    let mut prev = None::<f64>;
    let mut out = Vec::new();
    for item in items {
        let w = match item {
            AttachItem::Media { size, .. } => size[0],
            AttachItem::Note { width, .. } | AttachItem::Sheet { width, .. } | AttachItem::Card { width, .. } => *width,
        };
        if let Some(pw) = prev {
            x += pw / 2.0 + geometry.pad + w / 2.0;
        }
        prev = Some(w);
        let pos = [x, start[1]];
        match item {
            AttachItem::Media { file, size } => {
                let mut args = json!({ "file": file, "pos": pos, "size": size });
                match into {
                    Some(f) => args["parent"] = json!(f),
                    None => args["region"] = snap.region_at(None, pos).map_or_else(|| json!("main"), |r| json!(r)),
                }
                out.push(json!({ "name": "attach", "args": args }));
            }
            AttachItem::Note { title, body, kind, .. } => {
                let idx = out.len();
                let mut args = json!({ "title": title, "body": body, "status": "confirmed" });
                if let Some(k) = kind {
                    args["kind"] = json!(k);
                }
                out.push(json!({ "name": "create", "args": args }));
                out.push(json!({ "name": "place", "args": place_args(snap, json!(format!("${idx}")), pos, into, None) }));
            }
            AttachItem::Card { steps, node, .. } => {
                out.extend(steps.iter().cloned());
                out.push(json!({ "name": "place", "args": place_args(snap, json!(node), pos, into, None) }));
            }
            AttachItem::Sheet { title, headers, rows, .. } => {
                let add_cols: Vec<Value> = headers.iter().enumerate().map(|(i, l)| json!({ "key": format!("c{}", i + 1), "label": l })).collect();
                let add_rows: Vec<Value> = rows
                    .iter()
                    .map(|r| {
                        let mut cells = serde_json::Map::new();
                        for (i, v) in r.iter().enumerate() {
                            if !v.is_empty() {
                                cells.insert(format!("c{}", i + 1), Value::String(v.clone()));
                            }
                        }
                        json!({ "cells": cells })
                    })
                    .collect();
                let mut args = json!({ "title": title, "pos": pos, "add_cols": add_cols, "add_rows": add_rows });
                match into {
                    Some(f) => args["parent"] = json!(f),
                    None => args["region"] = snap.region_at(None, pos).map_or_else(|| json!("main"), |r| json!(r)),
                }
                out.push(json!({ "name": "update_sheet", "args": args }));
            }
        }
    }
    out
}

/// 选中的实例里真正被拖的那些：祖先（沿 `parent` 往上）也被选中的不算，它跟着框走。
/// 界面画拖动预览、松手发 `Shift` 都用这一份，否则框里的卡会被拽出框、预览里也位移两次。
pub fn lifted(snap: &Snapshot, ids: &std::collections::HashSet<Id>) -> std::collections::HashSet<Id> {
    let held = |id: &Id| kb_layout::space::ancestors(snap, *id).skip(1).any(|a| ids.contains(&a.id));
    ids.iter().filter(|id| !held(id)).copied().collect()
}

/// 拖动松手的那批 `move`：每个实例先换算到当前空间 here 加上位移（拖着的时候白板就是这么画的），
/// 再换算进落下的空间 into；into 和原来的父级不同就带 `parent`（拖进 / 拖出框）。
/// 位移按层换算不另写：第二层的卡换算回自己的框时自然除以比例。几何和命令层同一个函数（kb-layout `space.rs`）。
/// 卡 node（新建的是 batch 第 0 步的 "$0"，托盘拖上白板的是已有的卡 id）放在 here 空间的 pos：在框里就放进那个框，在根空间就放进 pos 落在的区域。
pub fn place_args(snap: &Snapshot, node: Value, pos: [f64; 2], here: Option<Id>, style: Option<String>) -> Value {
    let mut args = spot_args(snap, pos, here);
    args["node"] = node;
    args["style"] = json!(style);
    args
}

/// 已经在别处的实例 inst（收集盒白板里的卡、收回的子白板）挪到 here 空间的 pos：落点规则同 `place_args`，挪的是它本身，不另建实例。
pub fn move_args(snap: &Snapshot, inst: Id, pos: [f64; 2], here: Option<Id>) -> Value {
    let mut args = spot_args(snap, pos, here);
    args["instance"] = json!(inst);
    args
}

/// 摆到哪：框里（parent，局部坐标）或根空间里落点所在的那块白板（region）。place、move、nest_board 共用。
pub fn spot_args(snap: &Snapshot, pos: [f64; 2], here: Option<Id>) -> Value {
    match here {
        Some(f) => json!({ "pos": pos, "parent": f }),
        None => json!({ "pos": pos, "region": snap.region_at(None, pos).map_or_else(|| json!("main"), |r| json!(r)) }),
    }
}

/// 目录视图"移到…"和拖到树上另一块白板：ids 各一步 `move` 到白板 to 上直接摆着，bring 里还没上板的卡各一步 `place`，
/// 都落在那里的空位（和收集盒照建议放同一个找法，一张张往工作快照里摆，后一张看得见前一张）。
/// 已经直接摆在 to 上的、装着 to 的框（含它自己）不挪；跟着选中的框走的不单独挪。
pub fn gather_steps(snap: &Snapshot, settings: &kb_command::Settings, ids: &std::collections::HashSet<Id>, bring: &[Id], to: Space) -> Vec<Value> {
    let (region, parent) = (to.region(), to.parent());
    let around: Vec<Id> = parent.map(|f| kb_layout::space::ancestors(snap, f).map(|i| i.id).collect()).unwrap_or_default();
    let lifted = lifted(snap, ids);
    let moving = |i: &Instance| lifted.contains(&i.id) && !(i.region == region && i.parent == parent) && !around.contains(&i.id);
    let sizes = kb_layout::space::Spaces::of(snap, settings.space.geometry());
    // 先把要挪的从原处拿开，它们不能互相占位。
    let mut work = snap.clone();
    work.instances.retain(|i| !moving(i));
    let mut out: Vec<Value> = snap
        .instances
        .iter()
        .filter(|i| moving(i))
        .map(|i| {
            let pos = kb_command::room_in(&work, &settings.space, region, parent, None, sizes.size(i.id), &Default::default()).pos;
            work.instances.push(Instance { region, parent, pos, ..i.clone() });
            let args = match parent {
                Some(f) => json!({ "instance": i.id, "pos": pos, "parent": f }),
                None => json!({ "instance": i.id, "pos": pos, "parent": "root", "region": region }),
            };
            json!({ "name": "move", "args": args })
        })
        .collect();
    let slot = settings.space.geometry().slot;
    for &node in bring {
        let pos = kb_command::room_in(&work, &settings.space, region, parent, None, slot, &Default::default()).pos;
        // 工作快照里占住这一格（实例 id 借节点的：只为找空位，不会写出去）。
        work.instances.push(Instance { id: node, node, region, parent, pos, size: None, style: None, pad: None, z: None });
        let args = match parent {
            Some(f) => json!({ "node": node, "pos": pos, "parent": f }),
            None => json!({ "node": node, "pos": pos, "region": region }),
        };
        out.push(json!({ "name": "place", "args": args }));
    }
    out
}

/// "白板"的 batch：建子白板（"$0"，kind = group，空着也是框）、放在 ids 的正中（"$1" 是放好的实例；ids 为空就放在 at 换算进 into 后的局部坐标）、ids 各自挪进去。
/// 挪进去的局部坐标就用它们在 into 空间里的位置：框的局部原点由排版按子项算（kb-layout），彼此的位置不变。
pub fn frame_steps(snap: &Snapshot, geometry: kb_layout::space::Geometry, ids: &[Id], here: Option<Id>, into: Option<Id>, at: [f64; 2]) -> Vec<Value> {
    let spaces = kb_layout::space::Spaces::of(snap, geometry);
    let kids: Vec<(Id, [f64; 2])> = snap.instances.iter().filter(|i| ids.contains(&i.id)).map(|i| (i.id, spaces.convert(i.parent, into, i.pos))).collect();
    let n = kids.len() as f64;
    let mid = if kids.is_empty() { spaces.convert(here, into, at) } else { kids.iter().fold([0.0, 0.0], |c, (_, p)| [c[0] + p[0] / n, c[1] + p[1] / n]) };
    let moves = kids.iter().map(|(id, p)| json!({ "name": "move", "args": { "instance": id, "pos": p, "parent": "$1" } }));
    let head = [
        json!({ "name": "create", "args": { "title": NEW_FRAME, "kind": kb_domain::board::KIND } }),
        json!({ "name": "place", "args": place_args(snap, json!("$0"), mid, into, None) }),
    ];
    head.into_iter().chain(moves).collect()
}

pub fn drop_moves(snap: &Snapshot, geometry: kb_layout::space::Geometry, ids: &[Id], delta: [f64; 2], here: Option<Id>, into: Option<Id>) -> Vec<Value> {
    let spaces = kb_layout::space::Spaces::of(snap, geometry);
    let ids: std::collections::HashSet<&Id> = ids.iter().collect();
    // 严格落在使用者松手的世界位置（换算进目标空间 into）：不做反向避让弹射，避免拖到白板边缘时被弹飞到另一头；
    // 若超出框边，由命令层 hold_still 只向该侧平滑扩大白板。
    // 拿起来的一律放到最上面（"z": "top"，和移动同一步、同一次撤销）；一起拿的按原来的上下顺序放，彼此叠的次序不变。
    // 组件和卡一样拿（`move` 命令认组件 id）：位置和父级字段同名，一起按 (z, id) 序排。
    let mut picked: Vec<((f64, Id), Id, Option<Id>, [f64; 2])> = snap.instances.iter().map(|i| (i.layer(), i.id, i.parent, i.pos)).chain(snap.components.values().map(|c| (c.layer(), c.id, c.parent, c.pos))).filter(|p| ids.contains(&p.1)).collect();
    picked.sort_unstable_by(|a, b| kb_domain::layer_cmp(a.0, b.0));
    picked
        .into_iter()
        .map(|(_, id, parent, pos)| {
            let p = spaces.convert(parent, here, pos);
            let pos = spaces.convert(here, into, [p[0] + delta[0], p[1] + delta[1]]);
            let mut args = json!({ "instance": id, "pos": pos, "z": "top" });
            if parent != into {
                args["parent"] = into.map_or_else(|| json!("root"), |f| json!(f));
            }
            json!({ "name": "move", "args": args })
        })
        .collect()
}

/// 建卡 + 放到白板是一次操作（第二步用 "$0" 指第一步新建的节点；`place` 的结果在 results[1]）。
/// pos 是空间 here 的坐标，放进空间 into（换成它的局部坐标，和 `attach_steps` 同一个换法）。
/// 新卡不写标题：空标题各处显示成灰的"无标题"（kb-theme untitled.rs），用户在卡上直接写。
/// 普通卡不写 kind：命令层的 kind 是字符串、缺省才取默认，写 null 整批作废（便签、双击新卡曾因此建不出来）。
pub fn create(snap: &Snapshot, geometry: kb_layout::space::Geometry, pos: [f64; 2], here: Option<Id>, into: Option<Id>, kind: Option<&str>, style: Option<String>) -> Vec<Value> {
    let mut args = json!({});
    if let Some(k) = kind {
        args["kind"] = json!(k);
    }
    let pos = kb_layout::space::Spaces::of(snap, geometry).convert(here, into, pos);
    vec![json!({ "name": "create", "args": args }), json!({ "name": "place", "args": place_args(snap, json!("$0"), pos, into, style) })]
}

/// 改字；带 resize 时和改尺寸（move 到原位、带 size）合成一批。
pub fn patch(snap: &Snapshot, node: Id, title: Option<String>, body: Option<String>, resize: Option<(Id, [f64; 2])>) -> Vec<Value> {
    let mut steps = Vec::new();
    if title.is_some() || body.is_some() {
        steps.push(json!({ "name": "patch", "args": { "node": node, "title": title, "body": body } }));
    }
    if let Some((i, size)) = resize.and_then(|(id, size)| snap.instance(id).filter(|i| i.size != Some(size)).map(|i| (i, size))) {
        steps.push(json!({ "name": "move", "args": { "instance": i.id, "pos": i.pos, "size": size } }));
    }
    steps
}

/// 每张卡每个属性一步。
pub fn set_props(nodes: &[Id], props: &[(String, String)]) -> Vec<Value> {
    nodes.iter().flat_map(|n| props.iter().map(move |(k, v)| json!({ "name": "set_property", "args": { "node": n, "key": k, "value": v } }))).collect()
}

/// 把卡挂到 `to` 下面（自己不挂自己）。
pub fn reparent(nodes: &[Id], to: Id) -> Vec<Value> {
    nodes.iter().filter(|&&n| n != to).map(|n| json!({ "name": "reparent", "args": { "node": n, "to": to } })).collect()
}

/// 往笔记里插文件：从 after 那块之后起一个接一个。
pub fn insert(node: Id, files: &[PathBuf], after: Option<usize>) -> Vec<Value> {
    files.iter().enumerate().map(|(k, file)| json!({ "name": "attach", "args": { "file": file, "into": { "note": node, "after_block": after.map(|a| a + k) } } })).collect()
}

/// 编辑页里块的位置 / 尺寸。
pub fn blocks(moves: &[(Id, [f64; 2], [f64; 2])]) -> Vec<Value> {
    moves.iter().map(|(id, pos, size)| json!({ "name": "move", "args": { "instance": id, "pos": pos, "size": size } })).collect()
}

/// 整理布局算出的每个实例的新位置。
pub fn moves(placed: impl IntoIterator<Item = (Id, [f64; 2])>) -> Vec<Value> {
    placed.into_iter().map(|(inst, pos)| json!({ "name": "move", "args": { "instance": inst, "pos": pos } })).collect()
}
