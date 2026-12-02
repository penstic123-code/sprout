//! 演示板上用户的两颗钮各是哪一批命令（design/ai-demo.md「保留」「撤销」）：只算步骤，执行和记撤销在 ops.rs。

use std::collections::HashSet;

use kb_domain::{demo, Id, Snapshot, Status};
use kb_layout::{
    place::Rect,
    room::{Level, room},
    space::{Geometry, Spaces},
};
use serde_json::{json, Value};

/// 保留：一个 batch —— 枢纽卡改回普通卡（kind 用命令层默认的 note）、去掉框覆盖（淡紫、星芒跟着没了）、挪到主地图根空间的空位。
/// 近点 = 板里的卡在主地图根空间的别的实例（这一轮讲到的卡）的中心，没有就是 centre（当前镜头中心，根空间坐标）；
/// 空位走 `kb_layout::room` 第 1 步（根空间一定有空处，不推人、永远不压别人；design/map.md 第 7 节）。
pub fn keep(snap: &Snapshot, g: Geometry, gap: f64, board: Id, centre: [f64; 2]) -> Vec<Value> {
    let Some(frame) = demo::frame(snap, board).and_then(|f| snap.instance(f)) else { return Vec::new() };
    let spaces = Spaces::of(snap, g);
    let inside: Vec<Id> = snap.instances.iter().filter(|i| i.parent == Some(frame.id)).map(|i| i.node).collect();
    let root = |i: &&kb_domain::Instance| i.parent.is_none() && kb_domain::board::on_map(snap, i);
    let sibs: Vec<(Id, Rect)> = snap.instances.iter().filter(root).map(|i| (i.id, Rect { c: i.pos, s: spaces.size(i.id) })).collect();
    let near: Vec<[f64; 2]> = snap.instances.iter().filter(root).filter(|i| inside.contains(&i.node)).map(|i| i.pos).collect();
    let near = if near.is_empty() { centre } else { [0, 1].map(|a| near.iter().map(|p| p[a]).sum::<f64>() / near.len() as f64) };
    let pos = room(&[Level { sibs, frame: None }], spaces.size(frame.id), near, gap, &HashSet::new()).pos;
    keep_at(frame, json!({ "instance": frame.id, "pos": pos, "parent": "root" }))
}

/// 保留并摆到给定位置（收集盒托盘拖出演示板）：to 是 `move` 的参数（落点、框或白板，`board_steps::move_args`）。框里的卡跟着框走，不另建。
pub fn keep_at(frame: &kb_domain::Instance, to: Value) -> Vec<Value> {
    vec![
        json!({ "name": "patch", "args": { "node": frame.node, "kind": "note" } }),
        json!({ "name": "style", "args": { "target": frame.id } }),
        json!({ "name": "move", "args": to }),
    ]
}

/// 拿掉（不在撤销栈顶时）：一次用户删除 —— 枢纽卡连同它的框实例、板里只在板上的新草稿卡；别的卡只拿掉板里的实例。
/// 已经拖出板的卡不再是板的子项，不碰。
pub fn remove(snap: &Snapshot, board: Id) -> Vec<Value> {
    let Some(frame) = demo::frame(snap, board) else { return Vec::new() };
    let only_here = |n: Id| snap.instances.iter().filter(|i| i.node == n).all(|i| i.parent == Some(frame));
    let (mut nodes, mut instances) = (vec![board], Vec::new());
    for i in snap.instances.iter().filter(|i| i.parent == Some(frame)) {
        match snap.nodes.get(&i.node) {
            Some(n) if n.status == Status::Draft && only_here(n.id) => nodes.push(n.id),
            _ => instances.push(i.id),
        }
    }
    vec![json!({ "name": "delete", "args": { "nodes": nodes, "instances": instances } })]
}
