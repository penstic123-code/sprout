//! 命令 map（design/map.md 第 9 节）：把区域移成单独的地图（带 M4 传送门）、把独立地图收回当区域，或新建一张空白独立地图。
//! 移成单独地图只能由用户手动触发（AI 仅在用户明确要求时调用，绝不主动建议）。全部一次操作、一次撤销。

use kb_domain::{board, portal, shelf, Change, Component, Id, Instance, Node, Note, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id, notes::note_of};

pub struct MapCmd;

#[derive(Deserialize)]
struct Args {
    /// 区域或独立地图的框实例 id（`new = true` 时可省略）。
    frame: Option<Id>,
    /// true = 移成单独的地图（原位置放一枚 M4 传送门）；false = 收回当区域。
    #[serde(default)]
    out: bool,
    /// true = 在架子根新建一张空白独立地图（`kind = "map"` 枢纽卡 + 空框实例）。
    #[serde(default)]
    new: bool,
    /// 新建地图的标题（默认 `"新地图"`）。
    title: Option<String>,
    /// `out = false` 时收回到的目标区域（id 或名字，缺省主白板）。
    region: Option<String>,
    /// `out = false` 时收回到的目标父框实例 id（`"root"` 或省略 = 根空间）。
    parent: Option<String>,
    /// `out = false` 时收回到的位置 `[x, y]`（省略则走 `spot::room_in` 自动找空位）。
    pos: Option<[f64; 2]>,
}

impl Command for MapCmd {
    fn name(&self) -> &'static str {
        "map"
    }

    fn schema(&self) -> Value {
        obj(
            "管理独立地图：out=true 把区域移成单独地图并在原处放一枚传送门；out=false 把独立地图收回当区域；new=true 新建一张空白独立地图。仅在用户明确要求时调用，AI 不主动建议把区域变成地图。",
            &[
                ("frame", id("区域或独立地图的框实例 id（new=true 时省略）")),
                ("out", boolean("true = 移成单独地图，false = 收回当区域")),
                ("new", boolean("true = 新建一张空白独立地图")),
                ("title", string("新建地图标题（仅 new=true 有效，默认“新地图”）")),
                ("region", id("收回到的目标区域 id 或名字（仅 out=false 有效，缺省主白板）")),
                ("parent", id("收回到的父框实例 id，root 为根空间（仅 out=false 有效）")),
                ("pos", pair("收回到的位置 [x, y]（仅 out=false 有效，省略自动找空位）")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.new {
            return plan_new(cx, a.title.as_deref());
        }
        let frame_id = a.frame.ok_or("需要提供 frame（框实例 id）")?;
        if a.out {
            plan_out(cx, frame_id)
        } else {
            plan_in(cx, frame_id, a.region.as_deref(), a.parent.as_deref(), a.pos)
        }
    }
}

/// 在架子根新建一张空白独立地图。
fn plan_new(cx: &Cx, title: Option<&str>) -> Result<Plan, String> {
    let mut changes = Vec::new();
    if !cx.snap.regions.contains_key(&shelf::ID) {
        changes.push(Change::Region { before: None, after: Some(shelf::region()) });
    }
    let title = title.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("新地图").to_string();
    let node_id = new_id();
    let frame_id = new_id();
    let node = Node { id: node_id, kind: board::MAP.into(), status: Status::Confirmed, title, body: String::new(), aliases: vec![] };
    changes.push(Change::Note { before: None, after: Some(Note { node, relations: vec![], props: Default::default() }) });
    changes.push(Change::Instance {
        before: None,
        after: Some(Instance { id: frame_id, node: node_id, region: shelf::ID, parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None }),
    });
    Ok(Plan::write(changes, json!({ "frame": frame_id, "node": node_id })))
}

/// 把区域移出成单独地图（架子根 + `kind = "map"` + 原位放置 M4 传送门）。
fn plan_out(cx: &Cx, frame_id: Id) -> Result<Plan, String> {
    let snap = cx.snap;
    let before = snap.instance(frame_id).ok_or("找不到这个区域")?;
    let hub = snap.nodes.get(&before.node).ok_or("找不到区域的枢纽卡")?;
    if !board::is_frame(snap, before) {
        return Err("只有区域（框）才能移成单独的地图".into());
    }
    let on_shelf_root = shelf::holds(before) && before.parent.is_none();
    if on_shelf_root && hub.kind == board::MAP {
        return Err("这已经是一张单独的地图".into());
    }
    let mut changes = Vec::new();
    if !snap.regions.contains_key(&shelf::ID) {
        changes.push(Change::Region { before: None, after: Some(shelf::region()) });
    }
    // 枢纽卡 kind 改成 map。
    if hub.kind != board::MAP {
        let before_note = note_of(snap, hub.id);
        let mut after_note = before_note.clone();
        after_note.node.kind = board::MAP.into();
        changes.push(Change::Note { before: Some(before_note), after: Some(after_note) });
    }
    if on_shelf_root {
        // 原本就在架子根（如收集盒白板设为地图）：只改 kind，不放传送门。
        return Ok(Plan::write(changes, json!({ "frame": before.id, "node": hub.id })));
    }
    // 整棵子树搬到架子根，原位置留一枚指向该地图的 M4 火车样式传送门。
    changes.extend(super::move_::relocate(snap, before, Instance { region: shelf::ID, parent: None, pos: [0.0, 0.0], ..before.clone() }));
    let portal_id = new_id();
    let data = serde_json::to_string(&portal::Portal { to: before.id, look: portal::default_look(true).into(), cover: None }).map_err(|e| e.to_string())?;
    changes.push(Change::Component {
        before: None,
        after: Some(Component {
            id: portal_id,
            kind: portal::KIND.into(),
            region: before.region,
            parent: before.parent,
            pos: before.pos,
            size: None,
            data,
            z: before.z.unwrap_or(0.0),
        }),
    });
    Ok(Plan::write(changes, json!({ "frame": before.id, "node": hub.id, "portal": portal_id })))
}

/// 把独立地图收回当区域（搬回指定区域 / 父框 / 位置，缺省走 `spot::room_in` 找空位，枢纽卡 `kind` 改回 `"group"`）。
fn plan_in(cx: &Cx, frame_id: Id, region: Option<&str>, parent: Option<&str>, pos: Option<[f64; 2]>) -> Result<Plan, String> {
    let snap = cx.snap;
    let before = snap.instance(frame_id).ok_or("找不到这张地图")?;
    let hub = snap.nodes.get(&before.node).ok_or("找不到地图的枢纽卡")?;
    let mut changes = Vec::new();
    let parent_inst = parent.map(|p| super::move_::frame(snap, p, Some(before.id))).transpose()?.flatten();
    let target_parent = parent_inst.map(|f| f.id);
    let target_region = if let Some(f) = parent_inst {
        f.region
    } else if let Some(r) = region {
        r.parse::<Id>()
            .ok()
            .and_then(|id| snap.regions.get(&id))
            .or_else(|| snap.region_named(r))
            .filter(|r| r.page.is_none() && r.id != shelf::ID)
            .map(|r| r.id)
            .ok_or("找不到目标白板")?
    } else if let Some(r) = snap.region_named(&cx.settings.space.default_board).filter(|r| r.page.is_none() && r.id != shelf::ID) {
        r.id
    } else if let Some(r) = snap.regions.values().find(|r| r.page.is_none() && r.id != shelf::ID) {
        r.id
    } else {
        let new_r = cx.settings.space.new_board(&cx.settings.space.default_board);
        let id = new_r.id;
        changes.push(Change::Region { before: None, after: Some(new_r) });
        id
    };
    let pos = match pos {
        Some(p) => super::check_pos(p)?,
        None => {
            let size = before.size.unwrap_or(cx.settings.space.slot);
            crate::spot::room_in(snap, &cx.settings.space, target_region, target_parent, None, size, &cx.busy()).pos
        }
    };
    changes.extend(super::move_::relocate(snap, before, Instance { region: target_region, parent: target_parent, pos, ..before.clone() }));
    if hub.kind != board::KIND {
        let before_note = note_of(snap, hub.id);
        let mut after_note = before_note.clone();
        after_note.node.kind = board::KIND.into();
        changes.push(Change::Note { before: Some(before_note), after: Some(after_note) });
    }
    Ok(Plan::write(changes, json!({ "frame": before.id, "region": target_region, "parent": target_parent, "pos": pos })))
}
