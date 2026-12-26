//! 白板操作的步骤拼装：界面动作 → 命令层 `batch` 的 steps（纯函数，不碰库、不碰线程）。命令线程（ops.rs）发请求时拼。
//! 剩下的是逐个实例的小步骤（样式、拖动松手、改字）；建卡、建框、移到、摆文件、排布、锁定等有规则的整件事是命令层的复合命令（commands.md 4.4a）。
//! ops.rs 不再长出步骤 JSON（check-rules R20）。

use std::path::PathBuf;

use kb_domain::{Id, Snapshot};
use serde_json::{json, Value};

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

/// 拖动松手的那批 `move`：每个实例先换算到当前空间 here 加上位移（拖着的时候白板就是这么画的），
/// 再换算进落下的空间 into；into 和原来的父级不同就带 `parent`（拖进 / 拖出框）。
/// 位移按层换算不另写：第二层的卡换算回自己的框时自然除以比例。几何和命令层同一个函数（kb-layout `space.rs`）。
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


/// 从其他页面直接放到白板，每张卡复用命令层的当前白板和空位规则。
pub fn place_cards(nodes: &[Id]) -> Vec<Value> {
    nodes.iter().map(|node| json!({ "name": "place", "args": { "node": node } })).collect()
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

/// 全局速记小窗落到一块白板的复合步骤：`create`（结果 `$0`）+ `place`（`node: "$0"`，不传 `pos` 由命令层 `room` 自动找空处）。
pub fn quick_save(title: &str, body: &str, kind: Option<&str>, target: Option<&str>) -> Vec<Value> {
    let mut create = json!({ "title": title, "body": body });
    if let Some(k) = kind {
        create["kind"] = json!(k);
    }
    let mut steps = vec![json!({ "name": "create", "args": create })];
    if let Some(region) = target {
        steps.push(json!({ "name": "place", "args": { "node": "$0", "region": region } }));
    }
    steps
}
