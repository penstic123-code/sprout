//! 命令 map_set：改一张地图的名字和 / 或底纹（design/map.md 第 9 节），主地图和独立地图同一个入口。
//! 名字 = 地图枢纽卡的标题，底纹 = 地图框实例样式里的 `frame = "<皮肤名>"`；主地图没有框，借架子根上的名片（`board::MAIN`，第一次用才建）。
//! 一次操作、一次撤销。

use kb_domain::{board, shelf, Change, Id, Instance, Node, Note, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id, notes::note_of};

pub struct MapSet;

#[derive(Deserialize)]
struct Args {
    /// 独立地图的框实例 id；省略 = 主地图。
    frame: Option<Id>,
    title: Option<String>,
    /// 底纹：框皮肤名（主题 `[float_bar] map_backdrops`）。
    look: Option<String>,
}

impl Command for MapSet {
    fn name(&self) -> &'static str {
        "map_set"
    }

    fn schema(&self) -> Value {
        obj(
            "改一张地图的名字和 / 或底纹（主地图和独立地图同一个入口）。",
            &[
                ("frame", id("独立地图的框实例 id；省略 = 主地图")),
                ("title", string("新名字（不能为空）")),
                ("look", string("底纹：框皮肤名，如 none（桌面）、whiteboard、grid")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let title = a.title.as_deref().map(str::trim);
        if title == Some("") {
            return Err("地图名字不能为空".into());
        }
        let snap = cx.snap;
        // 取到要改的名片 / 地图框；主地图还没有名片就先备一张（existing = false，最后一起建）。
        let (mut inst, mut note, existing) = match a.frame {
            Some(f) => {
                let i = snap.instance(f).filter(|i| board::is_map(snap, i)).ok_or("找不到这张地图")?;
                (i.clone(), note_of(snap, i.node), true)
            }
            None => match board::main_hub(snap) {
                Some(i) => (i.clone(), note_of(snap, i.node), true),
                None => {
                    let node = Node { id: new_id(), kind: board::MAIN.into(), status: Status::Confirmed, title: board::MAIN_NAME.into(), body: String::new(), aliases: vec![] };
                    let i = Instance { id: new_id(), node: node.id, region: shelf::ID, parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None };
                    (i, Note { node, relations: vec![], props: Default::default() }, false)
                }
            },
        };
        let (was_note, was_inst) = (note.clone(), inst.clone());
        if let Some(t) = title {
            note.node.title = t.to_string();
        }
        if let Some(l) = a.look.as_deref() {
            inst.style = Some(format!("frame = \"{l}\""));
        }
        let mut changes = Vec::new();
        if existing {
            if note != was_note {
                changes.push(Change::Note { before: Some(was_note), after: Some(note) });
            }
            if inst != was_inst {
                changes.push(Change::Instance { before: Some(was_inst), after: Some(inst.clone()) });
            }
        } else {
            if !snap.regions.contains_key(&shelf::ID) {
                changes.push(Change::Region { before: None, after: Some(shelf::region()) });
            }
            changes.push(Change::Note { before: None, after: Some(note) });
            changes.push(Change::Instance { before: None, after: Some(inst.clone()) });
        }
        Ok(Plan::write(changes, json!({ "frame": inst.id, "node": inst.node })))
    }
}
