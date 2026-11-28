//! 白板操作的步骤拼装：界面动作 → 命令层 `batch` 的 steps（纯函数，不碰库、不碰线程）。命令线程（ops.rs）发请求时拼，
//! 界面线程画拖动预览时也要同一份规则（`lifted`）。ops.rs 不再长出步骤 JSON（check-rules R20）。

use std::path::PathBuf;

use kb_domain::{Id, Snapshot};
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
            AttachItem::Note { width, .. } | AttachItem::Sheet { width, .. } => *width,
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
    match here {
        Some(f) => json!({ "node": node, "pos": pos, "parent": f, "style": style }),
        None => {
            let region = snap.region_at(None, pos).map_or_else(|| json!("main"), |r| json!(r));
            json!({ "node": node, "region": region, "pos": pos, "style": style })
        }
    }
}

/// "白板"的 batch：建子白板（"$0"，kind = group，空着也是框）、放在 ids 的正中（"$1" 是放好的实例；ids 为空就放在 at）、ids 各自挪进去。
/// 挪进去的局部坐标就用它们在 here 空间里的位置：框的局部原点由排版按子项算（kb-layout），彼此的位置不变。
pub fn frame_steps(snap: &Snapshot, geometry: kb_layout::space::Geometry, ids: &[Id], here: Option<Id>, at: [f64; 2]) -> Vec<Value> {
    let spaces = kb_layout::space::Spaces::of(snap, geometry);
    let kids: Vec<(Id, [f64; 2])> = snap.instances.iter().filter(|i| ids.contains(&i.id)).map(|i| (i.id, spaces.convert(i.parent, here, i.pos))).collect();
    let n = kids.len() as f64;
    let mid = if kids.is_empty() { at } else { kids.iter().fold([0.0, 0.0], |c, (_, p)| [c[0] + p[0] / n, c[1] + p[1] / n]) };
    let moves = kids.iter().map(|(id, p)| json!({ "name": "move", "args": { "instance": id, "pos": p, "parent": "$1" } }));
    let head = [
        json!({ "name": "create", "args": { "title": NEW_FRAME, "kind": kb_domain::board::KIND } }),
        json!({ "name": "place", "args": place_args(snap, json!("$0"), mid, here, None) }),
    ];
    head.into_iter().chain(moves).collect()
}

pub fn drop_moves(snap: &Snapshot, geometry: kb_layout::space::Geometry, ids: &[Id], delta: [f64; 2], here: Option<Id>, into: Option<Id>) -> Vec<Value> {
    let spaces = kb_layout::space::Spaces::of(snap, geometry);
    let ids: std::collections::HashSet<&Id> = ids.iter().collect();
    // 从外面拖进某个框时，收集框里已有卡的外框：落点压到已有卡时按拖入方向贴到旁边、白板向该侧扩大；落空地则留原地。
    let mut taken: Vec<kb_layout::place::Rect> = into
        .map(|f| {
            snap.instances
                .iter()
                .filter(|k| k.parent == Some(f) && !ids.contains(&k.id))
                .map(|k| kb_layout::place::Rect { c: k.pos, s: spaces.size(k.id) })
                .collect()
        })
        .unwrap_or_default();
    snap.instances
        .iter()
        .filter(|i| ids.contains(&i.id))
        .map(|i| {
            let p = spaces.convert(i.parent, here, i.pos);
            let mut pos = spaces.convert(here, into, [p[0] + delta[0], p[1] + delta[1]]);
            if into.is_some() && i.parent != into {
                let from = spaces.convert(i.parent, into, i.pos);
                let size = spaces.size(i.id);
                pos = kb_layout::place::avoid_along(pos, from, size, &taken, geometry.pad);
                taken.push(kb_layout::place::Rect { c: pos, s: size });
            }
            let mut args = json!({ "instance": i.id, "pos": pos });
            if i.parent != into {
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
