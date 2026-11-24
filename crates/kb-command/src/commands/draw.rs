//! draw：抬笔后的一条笔迹落库（roadmap P5 包 ③）。采样、平滑在 kb-scene ink，拖动中的笔迹只在界面临时状态里。
//! 圈住了卡（members）就是语义笔迹：这里记下成员当时中心的外接框（anchor），画的时候按成员当前位置把轮廓映射过去。

use kb_domain::{Change, Id, Stroke, Tool};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

pub struct Draw;

#[derive(Deserialize)]
struct Args {
    region: Id,
    tool: Tool,
    points: Vec<[f64; 3]>,
    #[serde(default)]
    members: Vec<Id>,
}

impl Command for Draw {
    fn name(&self) -> &'static str {
        "draw"
    }

    fn schema(&self) -> Value {
        obj(
            "在白板上画一条笔迹（画笔或荧光笔）。圈住卡片时给 members，卡移动后圈跟着变。",
            &[
                ("region", string("区域 id")),
                ("tool", one_of("pen 画笔，highlighter 荧光笔", &["pen", "highlighter"])),
                ("points", array("点 [x, y, 压力 0–1]，世界坐标", json!({ "type": "array", "items": { "type": "number" }, "description": "[x, y, 压力]" }))),
                ("members", array("圈住的实例 id，可省略", json!({ "type": "string", "description": "实例 id" }))),
            ],
            &["region", "tool", "points"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if !cx.snap.regions.contains_key(&a.region) {
            return Err("找不到这块白板".into());
        }
        if a.points.len() < 2 {
            return Err("笔迹至少要两个点".into());
        }
        let found: Vec<&kb_domain::Instance> = a.members.iter().filter_map(|m| cx.snap.instances.iter().find(|i| i.id == *m)).collect();
        let anchor = bounds(found.iter().map(|i| i.pos));
        let members = found.iter().map(|i| i.id).collect();
        let id = new_id();
        let s = Stroke { id, region: a.region, tool: a.tool, points: a.points, members, anchor };
        Ok(Plan::write(vec![Change::Stroke { before: None, after: Some(s) }], json!({ "stroke": id })))
    }
}

/// 点的外接框；没有点就没有。
fn bounds(ps: impl Iterator<Item = [f64; 2]>) -> Option<[f64; 4]> {
    ps.fold(None, |b: Option<[f64; 4]>, p| Some(b.map_or([p[0], p[1], p[0], p[1]], |b| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])))
}
