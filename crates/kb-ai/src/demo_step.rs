//! 非命令工具 `demo_step`（design/ai-demo.md「做法」「目标白板」）：在这一条的目标白板上摆出这一步讲到的卡，返回消息里插的步骤块。
//! 目标白板由用户的星芒钮定（`Target`，随消息交来）：没选 = 会话自己的演示板（没有接着用的就先建：`kind: ai_demo` 的枢纽卡 +
//! 根空间一个带 `frame = "ai_demo"` 覆盖的实例）；新演示白板 = 这一条里另开一块；主白板 / 某块白板 = 直接摆在那块板上。
//! 写入全走命令层的一个 batch（actor = AI，权限照查）。还不在那块板上的卡按命令设置 `[ai_demo]` 的格子 `place` 进去：
//! 演示板上每一步从板上已有东西的下一行起（板是 AI 自己的）；用户的白板上这一步的格子整块找一个空位（kb-command `room_in`，
//! 近点 = 这一步讲到的、已经在板上的卡），永远不压用户的东西。已有的卡放的是另一个实例，原卡不动；新草稿第一次放进来，包含关系照常由 `nest::follow` 给。

use std::sync::Mutex;

use kb_command::{decode, render, Ctx, Engine};
use kb_domain::{board::{self, Space}, demo, Block, Id, Snapshot};
use serde_json::{json, Value};

use crate::{picks::Target, tools};

/// 这一轮的演示状态（session.rs 每轮开头换新）：会话、目标白板、这一轮刚开还没写进消息的演示板（枢纽卡）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Turn {
    pub session: Id,
    pub target: Target,
    pub board: Option<Id>,
}

/// 这一步从哪起：空间里已有东西就从最左那列、最下一行再下一行起（局部坐标），空的从原点起。
fn next_row(snap: &Snapshot, space: Space, pitch: [f64; 2]) -> [f64; 2] {
    let here = snap.instances.iter().filter(|i| i.region == space.region() && i.parent == space.parent());
    here.fold(None, |acc: Option<[f64; 2]>, i| Some(acc.map_or([i.pos[0], i.pos[1] + pitch[1]], |a| [a[0].min(i.pos[0]), a[1].max(i.pos[1] + pitch[1])]))).unwrap_or([0.0; 2])
}

/// 会话里还能接着用的演示板：先看这一轮刚开的；"新演示白板"只认这一轮的，否则再倒着找消息里的步骤块。
fn reusable(engine: &Engine, snap: &Snapshot, turn: &Turn) -> Result<Option<Id>, String> {
    let msgs = if turn.target == Target::NewDemo { Vec::new() } else { engine.store().messages(turn.session).map_err(|e| e.to_string())? };
    let older = msgs.iter().rev().flat_map(|m| m.blocks.iter().rev()).filter_map(|b| if let Block::DemoStep { board, .. } = b { Some(*board) } else { None });
    Ok(turn.board.into_iter().chain(older).find(|&b| demo::frame(snap, b).is_some()))
}

/// 执行一次 `demo_step`。返回（给模型的结果文字，原始结果，步骤块，写入时的操作 id）。
pub fn run(engine: &Engine, ctx: &Ctx, mut args: Value, last: &Mutex<Turn>) -> Result<(String, Value, Option<Block>, Option<String>), String> {
    decode(&tools::demo_step_schema(), &mut args, engine.store())?;
    let title = args["title"].as_str().ok_or("缺少 title")?.to_string();
    let total = args["total"].as_u64().map(|n| n as u32);
    let cards: Vec<Id> = args["cards"].as_array().ok_or("缺少 cards")?.iter().map(|c| c.as_str().and_then(|s| s.parse().ok()).ok_or_else(|| format!("不是卡片 id：{c}"))).collect::<Result<_, _>>()?;
    let snap = engine.store().snapshot();
    if let Some(bad) = cards.iter().find(|c| !snap.nodes.contains_key(c)) {
        return Err(format!("找不到卡片：{bad}"));
    }
    let turn = *last.lock().expect("演示板记录锁坏了");
    // 用户选的白板（还在的话）；没选、选的是演示板、或那块板已经没了，都落到演示板上。
    let chosen = match turn.target {
        Target::Board(id) => board::space(&snap, id).map(|(s, _)| (s, id)),
        Target::Main => snap.region_named(&engine.settings().space.default_board).map(|r| (Space::Root(r.id), r.id)),
        Target::Session | Target::NewDemo => None,
    };
    let demo_open = match chosen {
        Some(_) => None,
        None => reusable(engine, &snap, &turn)?.and_then(|b| Some((b, demo::frame(&snap, b)?))),
    };
    let space: Option<(Space, Id)> = chosen.or_else(|| demo_open.and_then(|(b, f)| snap.instance(f).map(|i| (Space::Frame { region: i.region, frame: f }, b))));
    let grid = &engine.settings().ai_demo;
    let mut steps = Vec::new();
    // 往哪个空间放：已有的空间直接写 id；新开的演示板是 batch 第 0、1 步（"$0" 枢纽卡、"$1" 框实例）。
    let into = match space {
        Some((Space::Frame { frame, .. }, _)) => json!({ "parent": frame.to_string() }),
        Some((Space::Root(region), _)) => json!({ "region": region.to_string() }),
        None => {
            let name = args["board"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or(&title);
            steps.push(json!({ "name": "create", "args": { "title": name, "kind": demo::KIND } }));
            steps.push(json!({ "name": "place", "args": { "node": "$0", "pos": [0.0, 0.0], "style": format!("frame = \"{}\"", demo::KIND) } }));
            json!({ "parent": "$1" })
        }
    };
    let on_board = |c: &Id| space.is_some_and(|(s, _)| snap.instances.iter().any(|i| i.node == *c && i.region == s.region() && i.parent == s.parent()));
    let new: Vec<Id> = cards.iter().copied().filter(|c| !on_board(c)).collect();
    let demo_space = |s: Space| s.parent().and_then(|f| snap.instance(f)).and_then(|f| snap.nodes.get(&f.node)).is_some_and(demo::is_demo);
    let origin = match space {
        Some((s, _)) if !demo_space(s) && !new.is_empty() => {
            // 用户的白板：这一步的格子当一整块找空位，格子的左上那格的中心就是起点。
            let (cols, rows) = (new.len().min(grid.cols).max(1), new.len().div_ceil(grid.cols.max(1)));
            let size = [cols as f64 * grid.pitch[0], rows as f64 * grid.pitch[1]];
            let here: Vec<[f64; 2]> = snap.instances.iter().filter(|i| cards.contains(&i.node) && i.region == s.region() && i.parent == s.parent()).map(|i| i.pos).collect();
            let near = (!here.is_empty()).then(|| [0, 1].map(|a| here.iter().map(|p| p[a]).sum::<f64>() / here.len() as f64));
            let c = kb_command::room_in(&snap, &engine.settings().space, s.region(), s.parent(), near, size, &Default::default()).pos;
            [c[0] - (size[0] - grid.pitch[0]) / 2.0, c[1] - (size[1] - grid.pitch[1]) / 2.0]
        }
        Some((s, _)) => next_row(&snap, s, grid.pitch),
        None => [0.0; 2],
    };
    for (n, c) in new.iter().enumerate() {
        let pos = [origin[0] + (n % grid.cols) as f64 * grid.pitch[0], origin[1] + (n / grid.cols) as f64 * grid.pitch[1]];
        let mut a = json!({ "node": c.to_string(), "pos": pos });
        a.as_object_mut().expect("是对象").extend(into.as_object().expect("是对象").clone());
        steps.push(json!({ "name": "place", "args": a }));
    }
    let v = if steps.is_empty() { None } else { Some(engine.exec("batch", json!({ "commands": steps }), ctx).map_err(|e| e.to_string())?) };
    let board = match space {
        Some((_, b)) => b,
        None => v.as_ref().and_then(|v| v["results"][0]["id"].as_str()).and_then(|s| s.parse::<Id>().ok()).ok_or("建演示板没有返回 id")?,
    };
    // 这一轮落在演示板上：记下它，同一次回复里下一步接着用（目标是普通白板时不记）。
    if chosen.is_none() {
        last.lock().expect("演示板记录锁坏了").board = Some(board);
    }
    let op = v.as_ref().and_then(|v| v["op"].as_str()).map(String::from);
    let raw = json!({ "board": board, "placed": new.len() });
    let out = render(&raw, engine.store(), &engine.settings().output)?;
    Ok((out, raw, Some(Block::DemoStep { board, title, cards, total }), op))
}
