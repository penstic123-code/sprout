//! 跨页放下只写一次。用执行时的快照排除重复项，并把这次操作号带回界面。
use kb_domain::{Id, Snapshot, board, deck, prop};
use serde_json::{Value, json};

use super::{Reply, Worker, steps};
use crate::{float_window::Peek, notice::Receipt};

pub enum Destination {
    Flash,
    Board,
    Plan,
    /// 已选具体落点（画布坐标、日历时间或目标），不能再按默认位置安放。
    At { commands: Vec<Value>, message: &'static str },
}

fn peek(nodes: &[Id], board: bool) -> Option<Peek> {
    match nodes {
        [node] if board => Some(Peek::Board(*node)),
        [node] => Some(Peek::Card(*node)),
        _ => None,
    }
}

pub(super) fn result(written: Option<Value>, message: &str, nodes: &[Id], board: bool) -> Reply {
    let Some(value) = written else { return Reply::Done };
    let count = nodes.len();
    let text = if !value["op"].is_string() {
        "内容没有变化".to_owned()
    } else if count > 1 {
        format!("{message} · {count} 张")
    } else {
        message.to_owned()
    };
    Reply::Saved(Receipt::new(text, peek(nodes, board), &value))
}

impl Worker {
    pub(super) fn deliver(&mut self, snap: &Snapshot, mut nodes: Vec<Id>, to: Destination) -> Reply {
        if nodes.is_empty() { return Reply::Done; }
        let mut seen = std::collections::HashSet::new();
        nodes.retain(|n| seen.insert(*n));
        if nodes.iter().any(|n| snap.nodes.get(n).is_none_or(|note| note.status.retired())) {
            return Reply::Failed("卡片已移除，未放入".into());
        }
        let already = |text, board, nodes: &[Id]| Reply::Saved(Receipt::new(text, peek(nodes, board), &Value::Null));
        match to {
            Destination::Flash => {
                let fresh: Vec<_> = nodes.iter().copied().filter(|n| deck::mark(snap, &snap.nodes[n]) != Some(deck::Mark::Card)).collect();
                if fresh.is_empty() { return already("已是闪卡", false, &nodes); }
                result(self.act("flashcard", json!({ "nodes": fresh, "on": true })), "已加入闪卡", &fresh, false)
            }
            Destination::Board => {
                // 闪卡和笔记引用同一张卡。已摆过的给定位入口，不复制第二张。
                let fresh: Vec<_> = nodes.iter().copied().filter(|&n| board::placed(snap, n).next().is_none()).collect();
                if fresh.is_empty() { return already("已在白板上", true, &nodes); }
                let commands = steps::place_cards(&fresh);
                result(self.batch(commands), "已放到白板", &fresh, true)
            }
            Destination::Plan => {
                // 快放只补足「待安排」需要的属性，已有日期和优先级都保留。
                let fresh: Vec<_> = nodes.iter().copied().filter(|&n| prop::of(snap, n, "importance").is_none() && prop::of(snap, n, "due").is_none()).collect();
                if fresh.is_empty() { return already("已在日程中", false, &nodes); }
                let commands = steps::set_props(&fresh, &[("importance".into(), "0.50".into())]);
                result(self.batch(commands), "已加入待安排", &fresh, false)
            }
            Destination::At { commands, message } => result(self.batch(commands), message, &nodes, false),
        }
    }

    /// 菜单、目录和拖放复用成功回执。已有卡包的卡仍允许明确改分组。
    pub(super) fn mark_cards(&mut self, snap: &Snapshot, args: Value) -> Reply {
        let Ok(nodes) = serde_json::from_value::<Vec<Id>>(args["nodes"].clone()) else {
            return Reply::Failed("没有找到卡片".into());
        };
        if args["on"] == true && args["deck"].is_null() {
            return self.deliver(snap, nodes, Destination::Flash);
        }
        let message = if args["on"] == false { "已取消闪卡" } else { "已加入卡包" };
        result(self.act("flashcard", args), message, &nodes, false)
    }

    /// AI 原文、会话出处和闪卡标记同一次落库，撤销也只有一步。
    pub(super) fn keep_answer(&mut self, args: Value) -> Reply {
        let message = if args["flashcard"] == true { "已制成闪卡" }
            else if args["to"] == "inbox" { "已存入收集盒" } else { "已放到白板" };
        let Some(value) = self.act("keep", args) else { return Reply::Done };
        let nodes: Vec<Id> = value["cards"].as_array().into_iter().flatten()
            .filter_map(|v| v.as_str()?.parse().ok()).collect();
        result(Some(value), message, &nodes, false)
    }

    pub(super) fn take_off(&mut self, snap: &Snapshot, ids: Vec<Id>) -> Reply {
        let nodes: Vec<_> = ids.iter().filter_map(|&i| snap.instance(i)).map(|i| i.node).collect();
        let all_off = nodes.iter().all(|n| board::placed(snap, *n).all(|i| ids.contains(&i.id)));
        let msg = if all_off { "已移到收集盒" } else { "已从这里移除" };
        result(self.act("unplace", json!({ "instances": ids })), msg, &nodes, false)
    }
}
