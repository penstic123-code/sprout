//! 命令 nest_board：把一整块白板（区域）放进另一块白板，成为那里的一块子白板（收集盒托盘拖出整块白板，design/inbox.md）。
//! 不复制：区域里原有的实例、组件、笔迹原样搬过去——根空间的挂到新框下，局部坐标不变，所以排版、嵌套的子白板、笔迹都还在；
//! 区域本身删掉（它就是这个框了），收集盒里也就没有它了。新建的只有框那张枢纽卡。一次操作、一次撤销。

use kb_domain::{Change, Component, Instance, Node, Note, Status, Stroke};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

pub struct NestBoard;

#[derive(Deserialize)]
struct Args {
    /// 要放进去的白板（区域 id）。
    board: kb_domain::Id,
    region: Option<String>,
    pos: [f64; 2],
    parent: Option<String>,
}

impl Command for NestBoard {
    fn name(&self) -> &'static str {
        "nest_board"
    }

    /// 只归用户：它删掉一个区域（整块搬走后区域就是那个框了），AI、MCP 不碰用户的白板结构（commands.md 4.3）。
    fn traits(&self) -> Traits {
        Traits { user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "把一整块白板放进另一块白板的某个位置，成为那里的子白板：里面的卡、子白板、组件、笔迹原样搬进去，原来那块白板不再单独存在。返回框的实例 id。",
            &[("board", id("要放进去的白板（区域 id）")), ("region", id("放到哪块白板（区域、子白板或地图的 id 或名字），不写放用户眼前那块")), ("pos", pair("中心位置 [x, y]")), ("parent", id("放进哪个框（框的实例 id），pos 是框里的局部坐标；不写放在根空间"))],
            &["board", "pos"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let src = cx.snap.regions.get(&a.board).filter(|r| r.page.is_none()).ok_or("没有这块白板")?.clone();
        let node = Node { id: new_id(), kind: kb_domain::board::KIND.into(), status: Status::Draft, title: src.name.clone(), body: String::new(), aliases: vec![] };
        let (space, mut changes) = crate::target::space(cx, a.region.as_deref(), a.parent.as_deref())?;
        let region = space.region();
        let (placed, frame) = super::place::put(cx, node.id, space, a.pos, None, None)?;
        changes.extend(placed);
        if region == src.id {
            return Err("不能把白板放进它自己里面".into());
        }
        let out = json!({ "id": frame, "instance": frame, "node": node.id, "region": region });
        changes.insert(0, Change::Note { before: None, after: Some(Note { node, relations: vec![], props: Default::default() }) });
        let s = cx.snap;
        // 区域里每样东西都换到目标白板；原来在根空间的挂到新框下（框里的照旧挂在原来的框上）。
        let under = |p: Option<kb_domain::Id>| p.or(Some(frame));
        changes.extend(s.instances.iter().filter(|i| i.region == src.id).map(|i| Change::Instance { before: Some(i.clone()), after: Some(Instance { region, parent: under(i.parent), ..i.clone() }) }));
        changes.extend(s.components.values().filter(|c| c.region == src.id).map(|c| Change::Component { before: Some(c.clone()), after: Some(Component { region, parent: under(c.parent), ..c.clone() }) }));
        changes.extend(s.strokes.values().filter(|t| t.region == src.id).map(|t| Change::Stroke { before: Some(t.clone()), after: Some(Stroke { region, parent: under(t.parent), ..t.clone() }) }));
        changes.push(Change::Region { before: Some(src), after: None });
        Ok(Plan::write(changes, out))
    }
}
