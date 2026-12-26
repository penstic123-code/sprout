//! 命令 arrange（Ctrl+L / AI 整理选区）：按力导向（默认）或结构化阵型（grid / tree / tb_tree / flow）排布一整块空间或选中的一组实例；一次操作、可撤销。
//! 数据库重建后把笔记摆回白板（kb-app `restore.rs`）也先摆成方格、再走这一条。

use std::collections::{HashMap, HashSet};

use kb_domain::{Id, Instance, RelationKind, RelationStatus};
use kb_layout::formation::{self, Item, Kind};
use serde::Deserialize;
use serde_json::{json, Value};

use super::batch::{run_steps, step};
use crate::command::*;

pub struct Arrange;

#[derive(Deserialize)]
struct Args {
    /// 框的实例 id；不写是根空间。
    space: Option<Id>,
    region: Option<String>,
    #[serde(default)]
    pinned: Option<HashSet<Id>>,
    /// 节点间距（世界坐标）：力导向布局的疏密，不写按默认槽距。
    spacing: Option<f64>,
    instances: Option<Vec<Id>>,
    layout: Option<String>,
    cols: Option<usize>,
}

impl Command for Arrange {
    fn name(&self) -> &'static str {
        "arrange"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "排布一块空间或选中的几个实例（force 力导向，或 grid / tree / tb_tree / flow 原地整齐排布），一次操作、可撤销。",
            &[
                ("region", id("白板（区域、子白板或地图的 id 或名字），不写用 instances 所在空间或当前白板")),
                ("space", id("框的实例 id，不写是根空间")),
                ("pinned", ids("钉住不动的实例")),
                ("spacing", number("力导向节点间距（世界坐标），可省略")),
                ("instances", ids("只整理这几个实例；不写整理整块空间")),
                ("layout", one_of("排布方式：force（力导向，默认）、grid（网格）、tree（横向树）、tb_tree（竖向树）、flow（步骤流）、topics（按主题紧凑排列）", &["force", "grid", "tree", "tb_tree", "flow", "topics"])),
                ("cols", integer("grid 或 flow 的列数，可省略")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let snap = cx.snap;
        let pinned = a.pinned.unwrap_or_default();
        let subset: Option<HashSet<Id>> = a.instances.as_ref().filter(|v| !v.is_empty()).map(|v| v.iter().copied().collect());
        let (region, space) = resolve_target(cx, a.region.as_deref(), a.space, a.instances.as_deref())?;
        let all_here: Vec<&Instance> = snap.instances.iter().filter(|i| i.parent == space && i.region == region).collect();
        let layout = a.layout.as_deref().unwrap_or("force");

        if layout == "force" {
            let spacing = a.spacing.unwrap_or(cx.settings.space.slot[0] + cx.settings.space.pad);
            let inst_of: HashMap<Id, Id> = all_here.iter().map(|i| (i.node, i.id)).collect();
            let edges = snap.relations.iter().filter(|r| r.live()).filter_map(|r| Some(kb_layout::Edge { a: *inst_of.get(&r.from)?, b: *inst_of.get(&r.to)?, weight: 1.0, lane: 0 })).collect();
            let nodes = all_here
                .iter()
                .map(|i| kb_layout::Node { id: i.id, pos: i.pos, pinned: pinned.contains(&i.id) || subset.as_ref().is_some_and(|s| !s.contains(&i.id)) })
                .collect();
            let force = kb_layout::get("force").ok_or("力导向布局没注册")?;
            let moves: Vec<_> = force.run(&kb_layout::Input { nodes, edges, spacing }).into_iter().map(|(inst, pos)| step("move", json!({ "instance": inst, "pos": pos }))).collect();
            return run_steps(cx, moves);
        }

        let cols = a.cols.map(|c| c.max(1));
        let kind = match layout {
            "grid" => Kind::Grid { cols },
            "tree" => Kind::TreeLr,
            "topics" => Kind::Topics,
            "tb_tree" => Kind::TreeTb,
            "flow" => Kind::Flow { cols },
            other => return Err(format!("不支持的 layout：{other}（可选：force / grid / tree / tb_tree / flow / topics）")),
        };

        let mut targets: Vec<&Instance> = all_here
            .into_iter()
            .filter(|i| subset.as_ref().is_none_or(|s| s.contains(&i.id)) && !pinned.contains(&i.id))
            .collect();
        if targets.is_empty() {
            return run_steps(cx, Vec::new());
        }
        // 按视觉阅读顺序（从上到下、从左到右）固定条目先后。
        targets.sort_by(|a, b| a.pos[1].total_cmp(&b.pos[1]).then(a.pos[0].total_cmp(&b.pos[0])).then(a.id.cmp(&b.id)));

        let sizes = cx.geo().ruler(snap).spaces();
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for i in &targets {
            let s = sizes.size(i.id);
            for axis in 0..2 {
                lo[axis] = lo[axis].min(i.pos[axis] - s[axis] / 2.0);
                hi[axis] = hi[axis].max(i.pos[axis] + s[axis] / 2.0);
            }
        }
        let anchor = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];

        let parent_of = if matches!(kind, Kind::TreeLr | Kind::TreeTb | Kind::Topics) {
            let inst_of: HashMap<Id, Id> = targets.iter().map(|i| (i.node, i.id)).collect();
            let mut map = HashMap::new();
            let mut rels: Vec<_> = snap
                .relations
                .iter()
                .filter(|r| r.live())
                .filter(|r| !snap.nodes.get(&r.from).is_some_and(|n| n.status.retired()) && !snap.nodes.get(&r.to).is_some_and(|n| n.status.retired()))
                .collect();
            rels.sort_by_key(|r| (r.status != RelationStatus::Confirmed, matches!(r.kind, RelationKind::Reference)));
            for r in rels {
                if let (Some(&from), Some(&to)) = (inst_of.get(&r.from), inst_of.get(&r.to))
                    && from != to
                {
                    map.entry(to).or_insert(from);
                }
            }
            map
        } else {
            HashMap::new()
        };

        let items: Vec<Item> = targets.iter().map(|i| Item { id: i.id, size: sizes.size(i.id), parent: parent_of.get(&i.id).copied() }).collect();
        let pad = cx.geo().pad;
        let col_gap = pad * cx.settings.space.pads[1];
        let edge_gap = col_gap + pad * 0.5;
        let gap = match kind {
            Kind::Grid { .. } | Kind::Topics => [pad, pad],
            Kind::TreeTb => [pad, edge_gap],
            _ => [edge_gap, pad],
        };
        let mut out = formation::run(kind, &items, gap);
        formation::shift(&mut out, anchor);

        let moves: Vec<_> = out.positions.into_iter().map(|(inst, pos)| step("move", json!({ "instance": inst, "pos": pos }))).collect();
        run_steps(cx, moves)
    }
}

fn resolve_target(cx: &Cx, region: Option<&str>, space: Option<Id>, instances: Option<&[Id]>) -> Result<(Id, Option<Id>), String> {
    let snap = cx.snap;
    if let Some(r) = region {
        if let Some(id) = r.parse::<Id>().ok().filter(|id| snap.regions.contains_key(id)) {
            return Ok((id, space));
        }
        let sp = crate::target::find(snap, cx.settings, r)?.ok_or_else(|| crate::target::unknown(r))?;
        return Ok((sp.region(), space.or_else(|| sp.parent())));
    }
    if let Some(first) = instances.unwrap_or(&[]).iter().find_map(|id| snap.instance(*id)) {
        return Ok((first.region, space.or(first.parent)));
    }
    let (sp, _made) = crate::target::space(cx, None, None)?;
    Ok((sp.region(), space.or_else(|| sp.parent())))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{Actor, Id};
    use serde_json::{json, Value};

    use crate::{commands::tests::MemStore, Ctx, Engine, Settings};

    fn engine() -> Engine {
        Engine::new(Arc::new(MemStore::default()), Settings::load(None).unwrap())
    }

    fn place_card(e: &Engine, ctx: &Ctx, board: &str, title: &str, pos: [f64; 2]) -> (Id, Id) {
        let node: Id = e.exec("create", json!({ "title": title }), ctx).unwrap()["id"].as_str().unwrap().parse().unwrap();
        let inst: Id = e.exec("place", json!({ "node": node, "region": board, "pos": pos }), ctx).unwrap()["instance"].as_str().unwrap().parse().unwrap();
        (node, inst)
    }

    #[test]
    fn arrange_subset_grid_and_tree_keep_other_cards_still() {
        let e = engine();
        let ctx = Ctx::new(Actor::Ai);
        let board = e.settings().space.default_board.clone();

        let (n1, i1) = place_card(&e, &ctx, &board, "甲", [100.0, 100.0]);
        let (n2, i2) = place_card(&e, &ctx, &board, "乙", [130.0, 140.0]);
        let (_n3, i3) = place_card(&e, &ctx, &board, "丙", [110.0, 220.0]);
        let (_n4, i4) = place_card(&e, &ctx, &board, "丁", [500.0, 400.0]);
        let (_n_untouched, i_far) = place_card(&e, &ctx, &board, "旁观卡", [2000.0, 2000.0]);

        let far_before = e.store().snapshot().instance(i_far).unwrap().pos;

        // 仅整理选中的 4 张卡成 2 列 grid，原地居中，不动旁观卡。
        e.exec("arrange", json!({ "instances": [i1, i2, i3, i4], "layout": "grid", "cols": 2 }), &ctx).unwrap();
        let snap = e.store().snapshot();
        assert_eq!(snap.instance(i_far).unwrap().pos, far_before, "未选中的旁观卡不动");

        let p1 = snap.instance(i1).unwrap().pos;
        let p2 = snap.instance(i2).unwrap().pos;
        let p3 = snap.instance(i3).unwrap().pos;
        let p4 = snap.instance(i4).unwrap().pos;
        assert!((p1[1] - p2[1]).abs() < 1e-6 && (p3[1] - p4[1]).abs() < 1e-6, "网格同行齐平");
        assert!((p1[0] - p3[0]).abs() < 1e-6 && (p2[0] - p4[0]).abs() < 1e-6, "网格同列对齐");

        // 连一条语义关系，按 tree 排布子集：n1 在左，n2 在右。
        e.exec("connect", json!({ "from": n1, "to": n2, "type": "supports" }), &ctx).unwrap();
        e.exec("arrange", json!({ "instances": [i1, i2], "layout": "tree" }), &ctx).unwrap();
        let s2 = e.store().snapshot();
        assert!(s2.instance(i1).unwrap().pos[0] < s2.instance(i2).unwrap().pos[0]);
        assert_eq!(s2.instance(i_far).unwrap().pos, far_before);
    }

    #[test]
    fn arrange_backwards_compatible_force_with_region_id_and_spacing() {
        let e = engine();
        let ctx = Ctx::new(Actor::User);
        let board = e.settings().space.default_board.clone();

        let (n1, i1) = place_card(&e, &ctx, &board, "一", [0.0, 0.0]);
        let (n2, i2) = place_card(&e, &ctx, &board, "二", [50.0, 0.0]);
        e.exec("connect", json!({ "from": n1, "to": n2 }), &ctx).unwrap();
        let region_id = e.store().snapshot().region_named(&board).unwrap().id;

        let out: Value = e.exec("arrange", json!({ "region": region_id, "space": null, "pinned": [i1], "spacing": 280.0 }), &ctx).unwrap();
        assert!(out["results"].is_array());
        let snap = e.store().snapshot();
        assert_eq!(snap.instance(i1).unwrap().pos, [0.0, 0.0], "pinned 实例不动");
        assert_ne!(snap.instance(i2).unwrap().pos, [50.0, 0.0], "非 pinned 实例按力导向移动");

        // 省略 region 与 instances 时，沿用 Cx::here 并支持 flow 与 tb_tree。
        e.set_here(Some(region_id), None);
        e.exec("arrange", json!({ "layout": "flow", "cols": 2 }), &ctx).unwrap();
        let s_flow = e.store().snapshot();
        assert!((s_flow.instance(i1).unwrap().pos[1] - s_flow.instance(i2).unwrap().pos[1]).abs() < 1e-6);

        let op_tb = e.exec("arrange", json!({ "layout": "tb_tree" }), &ctx).unwrap()["op"].as_str().unwrap().to_string();
        let s_tb = e.store().snapshot();
        assert!(s_tb.instance(i1).unwrap().pos[1] < s_tb.instance(i2).unwrap().pos[1]);

        e.exec("undo", json!({ "ops": [op_tb] }), &ctx).unwrap();
        assert_eq!(e.store().snapshot().instance(i1).unwrap().pos, s_flow.instance(i1).unwrap().pos);
    }
}
