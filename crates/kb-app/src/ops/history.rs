//! 撤销 / 重做栈（`History`）和它在命令线程上的动作：撤销、重做、整轮撤回、AI 一轮记账；栈里每一项是一次动作的操作 id。

use kb_domain::{Id, Snapshot};
use serde_json::json;

use super::{Reply, Request, Worker};

/// 撤销 / 重做栈：每一项是一次动作的操作 id（按发生顺序）。
#[derive(Default)]
pub(super) struct History {
    pub(super) undo: Vec<Vec<String>>,
    pub(super) redo: Vec<Vec<String>>,
    /// 最上面那组撤销是编辑页的写回，下一次带 join 的写回并进这组。别的动作、撤销都让它失效。
    pub(super) typing: bool,
    /// 板上「AI 改了 N 张」那一轮的操作（`Changed::ops`）；它不在撤销栈里了（用户自己 Ctrl+Z 撤了）就该收起那条。
    pub(super) turn: Vec<String>,
}

impl History {
    /// 删除 op 并进建卡的那组：最上面那组正是建这张卡的那一次（`created`），建了又删撤销起来什么也看不到，整组拿掉、删除也不记；
    /// 不是（中间又做过别的）就把删除照常记成一次，删了还能撤回来。两条操作都留在操作日志里。
    pub(super) fn fold(&mut self, op: String, created: impl Fn(&str) -> bool) {
        if self.undo.last().is_some_and(|g| matches!(g.as_slice(), [c] if created(c))) {
            self.undo.pop();
            self.typing = false;
        } else {
            self.record(vec![op]);
        }
    }

    /// 一组操作记成一次动作（新动作让"重做"作废）；空组不记。
    pub(super) fn record(&mut self, ops: Vec<String>) {
        self.typing = false;
        if !ops.is_empty() {
            self.undo.push(ops);
            self.redo.clear();
        }
    }

    /// 编辑页写回了一次：join（同一块里接着打的字）且上一个动作也是写回，就并进那一组，一次撤销撤掉。
    pub(super) fn typed(&mut self, op: String, join: bool) {
        match self.undo.last_mut() {
            Some(group) if join && self.typing => {
                group.push(op);
                self.redo.clear();
            }
            _ => self.record(vec![op]),
        }
        self.typing = true;
    }
}

impl Worker {
    /// 撤销最近一次动作。
    pub(super) fn undo(&mut self) {
        self.history.typing = false;
        if let Some(group) = self.history.undo.last().cloned() {
            self.undo_group(group);
        }
    }

    /// 「AI 改了 N 张」那一轮不在撤销栈里了：通知界面收起那条（自己发一个请求，回复走同一条路）。
    pub(super) fn forget_turn(&mut self) {
        if !self.history.turn.is_empty() && !self.history.undo.contains(&self.history.turn) {
            self.history.turn.clear();
            let _ = self.back.send(Request::TurnGone);
        }
    }

    /// 整轮撤回（`Request::Revert`）：不一定在栈顶，别的动作之后照样整轮撤掉。
    pub(super) fn revert(&mut self, ops: Vec<String>) {
        self.history.typing = false;
        self.undo_group(ops);
    }

    /// 撤销一组：整组合成一个操作（命令层 undo，一次事务）。整组撤不动（后来又被改过的对象不强撤，或最早的几条已归档）
    /// 就退成一条一条试，撤成的进重做栈，撤不动的留在撤销栈里原位——整轮 AI 撤了一半，剩下的既撤不动也做不回，所以不丢。
    pub(super) fn undo_group(&mut self, group: Vec<String>) -> bool {
        let undone: Vec<String> = if self.run("undo", json!({ "ops": group })).is_some() {
            group.clone()
        } else if group.len() == 1 {
            return false;
        } else {
            let done: Vec<String> = group.iter().rev().filter(|op| self.run("undo", json!({ "ops": [op] })).is_some()).cloned().collect();
            done.into_iter().rev().collect()
        };
        // 撤成的操作从栈里拿掉（不一定正好是一整组：收件箱一行的撤销只撤批里的一条）；撤不动的留在原位。
        self.history.undo.iter_mut().for_each(|g| g.retain(|op| !undone.contains(op)));
        self.history.undo.retain(|g| !g.is_empty());
        let complete = !group.is_empty() && undone.len() == group.len();
        if !undone.is_empty() {
            self.history.redo.push(undone);
        }
        complete
    }

    /// 重做最近撤销的动作：整组合成一个新操作，成为新的一组；做不了（后来又改过同一个对象）整组留在重做栈里。
    pub(super) fn redo(&mut self) {
        let Some(group) = self.history.redo.pop() else { return };
        match self.run("redo", json!({ "ops": group })).and_then(|o| o["op"].as_str().map(String::from)) {
            Some(op) => self.history.undo.push(vec![op]),
            None => self.history.redo.push(group),
        }
    }

    /// 撤掉演示板（`Request::RemoveDemo`）。开这块板的那一轮还在栈顶、而且那一轮没碰板外的卡，才整轮撤销；不然（后来的轮接着用这块板、那一轮还改了别的板）
    /// 撤销会连带撤掉不相干的改动，就走一次用户删除，只拿掉这块板。
    pub(super) fn remove_demo(&mut self, snap: &Snapshot, board: Id) -> Reply {
        let store = self.engine.store();
        let top = self.history.undo.last().is_some_and(|g| g.iter().any(|op| creates(store, op, board)) && crate::turn_changes::outside_demo(store, snap, g).cards.is_empty());
        if top {
            self.undo();
        } else {
            self.batch(crate::demo_steps::remove(snap, board));
        }
        Reply::Proposals(self.ai.proposals())
    }

    /// AI 一轮做完（`Request::Record`）：记成一组；演示板外有改动就回「AI 改了 N 张」。
    pub(super) fn record_turn(&mut self, snap: &Snapshot, ops: Vec<String>) -> Option<Reply> {
        let t = crate::turn_changes::outside_demo(self.engine.store(), snap, &ops);
        self.record(ops.clone());
        if t.cards.is_empty() {
            return None;
        }
        self.history.turn = ops.clone();
        Some(Reply::AiChanged(Some(crate::turn_changes::Changed { ops, n: t.cards.len(), boards: t.boards.into_iter().collect() })))
    }
}

/// 操作 op 是不是建出了笔记 node（那条操作里它从无到有）。
pub(super) fn creates(store: &dyn kb_domain::Store, op: &str, node: Id) -> bool {
    let rec = store.op(op).ok().flatten();
    rec.is_some_and(|r| r.op.changes.iter().any(|c| matches!(c, kb_domain::Change::Note { before: None, after: Some(n) } if n.node.id == node)))
}
