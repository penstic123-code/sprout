//! update_portal：建一个传送门组件，或修改它的目的地、贴纸样式与封面图（design/map.md 第 6 节）。
//! 存通用 `component` 表 JSON（kind = "portal"），不建笔记、不改表结构；走操作日志，一次撤销。

use kb_domain::{
    Id, Snapshot,
    portal::{self, Portal},
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::component::{At, open_or_new, save};
use crate::command::*;

pub struct UpdatePortal;

#[derive(Deserialize)]
struct Args {
    component: Option<Id>,
    region: Option<String>,
    pos: Option<[f64; 2]>,
    parent: Option<String>,
    to: Option<Id>,
    look: Option<String>,
    /// 封面图（库内 `files/<名>`）；传空串 `""` 清除封面。
    cover: Option<String>,
}

/// 判断目的地 `to` 是不是一张独立地图（`kind == "map"` 的框实例或节点）。
fn is_map_target(snap: &Snapshot, to: Id) -> bool {
    if let Some(inst) = snap.instance(to) {
        return snap.nodes.get(&inst.node).is_some_and(|n| n.kind == "map");
    }
    snap.nodes.get(&to).is_some_and(|n| n.kind == "map")
}

impl Command for UpdatePortal {
    fn name(&self) -> &'static str {
        "update_portal"
    }

    fn schema(&self) -> Value {
        obj_placed(
            "建或改传送门组件（不建笔记，一次撤销）。data 为 {to, look, cover?}；look 取 arch（拱门）/ car（汽车）/ train（火车）/ plane（飞机），区域和卡默认 arch，地图默认 train。",
            &[
                ("component", id("要改的传送门组件 id，不填新建")),
                ("to", id("目的地 id（卡节点、区域框实例、地图框实例或主地图 Region）；新建时必填")),
                ("look", one_of("贴纸样式", portal::LOOKS)),
                ("cover", string("封面图（库内 files/<名>）；空串表示清除封面")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if let Some(ref look) = a.look
            && !portal::is_valid_look(look)
        {
            return Err(format!("不支持的传送门样式：{look}"));
        }
        let at = At { region: a.region.as_deref(), pos: a.pos, parent: a.parent.as_deref() };
        let make = || {
            let to = a.to.ok_or("新建传送门要给 to")?;
            let look = a.look.clone().unwrap_or_else(|| portal::default_look(is_map_target(cx.snap, to)).into());
            let cover = a.cover.clone().filter(|s| !s.trim().is_empty());
            Ok(Portal { to, look, cover })
        };
        let (before, comp, mut p) = open_or_new(cx, portal::KIND, "传送门", a.component, at, make)?;
        if before.is_some() {
            if let Some(to) = a.to {
                p.to = to;
            }
            if let Some(look) = a.look {
                p.look = look;
            }
            if let Some(cover) = a.cover {
                p.cover = (!cover.trim().is_empty()).then_some(cover);
            }
        }
        let id = comp.id;
        Ok(Plan::write(vec![save(before, comp, &p)?], json!({ "component": id, "to": p.to, "look": p.look })))
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::{Id, Instance, Node, Snapshot, Status, portal};

    use super::is_map_target;

    #[test]
    fn map_target_uses_train_default_and_area_uses_arch() {
        let mut snap = Snapshot::default();
        snap.nodes.insert(Id(1), Node { id: Id(1), kind: "map".into(), status: Status::Confirmed, title: "工作地图".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(2), node: Id(1), region: Id(9), parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None });
        snap.nodes.insert(Id(3), Node { id: Id(3), kind: "group".into(), status: Status::Confirmed, title: "区域".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(4), node: Id(3), region: Id(9), parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None });

        assert_eq!(portal::default_look(is_map_target(&snap, Id(1))), "train");
        assert_eq!(portal::default_look(is_map_target(&snap, Id(2))), "train");
        assert_eq!(portal::default_look(is_map_target(&snap, Id(3))), "arch");
        assert_eq!(portal::default_look(is_map_target(&snap, Id(4))), "arch");
    }
}
