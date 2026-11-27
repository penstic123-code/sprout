//! 非命令工具 `demo_step`（design/ai-demo.md「做法」）：在 AI 自己的演示板上摆出这一步讲到的卡，返回消息里插的步骤块。
//! 写入全走命令层的一个 batch（actor = AI，权限照查）：会话里没有接着用的板就先建（`kind: ai_demo` 的枢纽卡 + 根空间一个
//! 带 `frame = "ai_demo"` 覆盖的实例），再把还不在板上的卡按命令设置 `[ai_demo]` 的格子 `place` 进去。
//! 已有的卡放的是第二个实例，原卡不动；新草稿第一次放进来，包含关系照常由 `nest::follow` 给。

use std::sync::Mutex;

use kb_command::{decode, render, Ctx, Engine};
use kb_domain::{demo, Block, Id, Snapshot};
use serde_json::{json, Value};

use crate::tools;

/// 板的格子：每一步从新的一行起，这一行之前已经用掉几行看板里已有实例的位置（局部坐标，行距 pitch[1]）。
fn rows_used(snap: &Snapshot, frame: Id, pitch: f64) -> usize {
    snap.instances.iter().filter(|i| i.parent == Some(frame)).map(|i| (i.pos[1] / pitch).round().max(0.0) as usize + 1).max().unwrap_or(0)
}

/// 会话里最后一块还能接着用的板：先看这一轮刚开的（还没写进消息），再倒着找消息里的步骤块。
fn reusable(engine: &Engine, snap: &Snapshot, session: Id, last: &Mutex<Option<(Id, Id)>>) -> Result<Option<(Id, Id)>, String> {
    let memo = last.lock().expect("演示板记录锁坏了").filter(|(s, _)| *s == session).map(|(_, b)| b);
    let msgs = engine.store().messages(session).map_err(|e| e.to_string())?;
    let older = msgs.iter().rev().flat_map(|m| m.blocks.iter().rev()).filter_map(|b| if let Block::DemoStep { board, .. } = b { Some(*board) } else { None });
    Ok(memo.into_iter().chain(older).find_map(|b| demo::frame(snap, b).map(|f| (b, f))))
}

/// 执行一次 `demo_step`。返回（给模型的结果文字，原始结果，步骤块，写入时的操作 id）。
pub fn run(engine: &Engine, ctx: &Ctx, session: Id, mut args: Value, last: &Mutex<Option<(Id, Id)>>) -> Result<(String, Value, Option<Block>, Option<String>), String> {
    decode(&tools::demo_step_schema(), &mut args, engine.store())?;
    let title = args["title"].as_str().ok_or("缺少 title")?.to_string();
    let cards: Vec<Id> = args["cards"].as_array().ok_or("缺少 cards")?.iter().map(|c| c.as_str().and_then(|s| s.parse().ok()).ok_or_else(|| format!("不是卡片 id：{c}"))).collect::<Result<_, _>>()?;
    let snap = engine.store().snapshot();
    if let Some(bad) = cards.iter().find(|c| !snap.nodes.contains_key(c)) {
        return Err(format!("找不到卡片：{bad}"));
    }
    let open = reusable(engine, &snap, session, last)?;
    let grid = &engine.settings().ai_demo;
    let mut steps = Vec::new();
    // 板的节点和框实例：接着用的直接写 id；新开的是 batch 第 0、1 步（"$0"、"$1"）。
    let (board, frame) = match open {
        Some((b, f)) => (json!(b), json!(f)),
        None => {
            let name = args["board"].as_str().filter(|s| !s.trim().is_empty()).unwrap_or(&title);
            steps.push(json!({ "name": "create", "args": { "title": name, "kind": demo::KIND } }));
            steps.push(json!({ "name": "place", "args": { "node": "$0", "pos": [0.0, 0.0], "style": format!("frame = \"{}\"", demo::KIND) } }));
            (json!("$0"), json!("$1"))
        }
    };
    let on_board = |c: &Id| open.is_some_and(|(_, f)| snap.instances.iter().any(|i| i.node == *c && i.parent == Some(f)));
    let new: Vec<Id> = cards.iter().copied().filter(|c| !on_board(c)).collect();
    let row = open.map_or(0, |(_, f)| rows_used(&snap, f, grid.pitch[1]));
    for (n, c) in new.iter().enumerate() {
        let pos = [(n % grid.cols) as f64 * grid.pitch[0], (row + n / grid.cols) as f64 * grid.pitch[1]];
        steps.push(json!({ "name": "place", "args": { "node": c, "pos": pos, "parent": frame } }));
    }
    let (board, op) = if steps.is_empty() {
        (board.as_str().and_then(|s| s.parse().ok()).ok_or("演示板 id 坏了")?, None)
    } else {
        let v = engine.exec("batch", json!({ "commands": steps }), ctx).map_err(|e| e.to_string())?;
        let id = |k: usize| v["results"][k]["id"].as_str().and_then(|s| s.parse::<Id>().ok());
        let board = match open {
            Some((b, _)) => b,
            None => id(0).ok_or("建演示板没有返回 id")?,
        };
        (board, v["op"].as_str().map(String::from))
    };
    *last.lock().expect("演示板记录锁坏了") = Some((session, board));
    let raw = json!({ "board": board, "placed": new.len() });
    let out = render(&raw, engine.store(), &engine.settings().output)?;
    Ok((out, raw, Some(Block::DemoStep { board, title, cards }), op))
}

