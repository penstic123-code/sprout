//! 一块白板 → JSON Canvas 1.0（jsoncanvas.org/spec/1.0，design/export.md 第 4 节）。
//! 卡 → `file` 节点指向导出的 `notes/<文件名>.md`；框 → `group` 节点；已确认的引用、语义关系 → 边。
//! 包含关系不画线（放进框就是属于）；建议的关系、线的弯法、笔迹、组件 JSON Canvas 表达不了或不该带走，不导。

use std::collections::HashMap;

use kb_domain::{Id, Region, RelationKind, RelationStatus, Snapshot};
use kb_layout::space::{Geometry, Spaces};
use serde_json::{json, Map, Value};

use super::{layout, names::Names, Settings};

pub fn board(snap: &Snapshot, region: &Region, spaces: &Spaces, g: Geometry, names: &Names, settings: &Settings) -> Value {
    let mut nodes = Vec::new();
    // 卡 → 它在这块白板上第一个实例的节点（边接在这里）。
    let mut at: HashMap<Id, String> = HashMap::new();
    for p in layout::board(snap, region.id, spaces, g) {
        let (Some(node), Some(file)) = (snap.nodes.get(&p.inst.node), names.file(p.inst.node)) else { continue };
        let id = p.inst.id.to_string();
        at.entry(node.id).or_insert_with(|| id.clone());
        // JSON Canvas 的 x、y 是左上角，整数像素。
        let mut n = Map::new();
        n.insert("id".into(), json!(id));
        n.insert("x".into(), json!((p.centre[0] - p.size[0] / 2.0).round() as i64));
        n.insert("y".into(), json!((p.centre[1] - p.size[1] / 2.0).round() as i64));
        n.insert("width".into(), json!(p.size[0].round() as i64));
        n.insert("height".into(), json!(p.size[1].round() as i64));
        if p.frame {
            n.insert("type".into(), json!("group"));
            n.insert("label".into(), json!(node.title));
        } else {
            n.insert("type".into(), json!("file"));
            n.insert("file".into(), json!(format!("{}/{file}.md", kb_domain::note::NOTES_DIR)));
        }
        if let Some(c) = settings.colour(p.inst.style.as_deref()) {
            n.insert("color".into(), json!(c));
        }
        nodes.push(Value::Object(n));
    }
    let edges: Vec<Value> = snap
        .relations
        .iter()
        .filter(|r| r.status == RelationStatus::Confirmed && !r.kind.is_structure() && r.from != r.to)
        .filter_map(|r| {
            let (from, to) = (at.get(&r.from)?, at.get(&r.to)?);
            let label = r.note.clone().or(match &r.kind {
                RelationKind::Semantic(t) => Some(t.clone()),
                _ => None,
            });
            Some((from, to, label))
        })
        .enumerate()
        .map(|(k, (from, to, label))| {
            let mut e = json!({ "id": format!("e{k}"), "fromNode": from, "toNode": to });
            if let Some(l) = label {
                e["label"] = json!(l);
            }
            e
        })
        .collect();
    json!({ "nodes": nodes, "edges": edges })
}
