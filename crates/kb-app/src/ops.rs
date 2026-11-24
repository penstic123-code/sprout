//! 用户在画布上的每个动作都翻译成命令层的命令（和 CLI、AI 走同一条路），
//! 并记着做过哪些操作，撤销 / 重做按"一次动作"为单位。
//! 一次动作可能是几个操作（建卡 = create + place，两步合成一组），撤销时一起回退。

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Id, Snapshot};
use serde_json::{json, Value};

/// 新建卡片的标题；用户马上会改，留空的话命令层不接受。
const NEW_TITLE: &str = "新卡片";

pub struct Ops {
    engine: Engine,
    /// 每一项是一次动作的操作 id（按发生顺序）。
    undo: Vec<Vec<String>>,
    redo: Vec<Vec<String>>,
}

impl Ops {
    pub fn new(engine: Engine) -> Self {
        Self { engine, undo: Vec::new(), redo: Vec::new() }
    }

    /// 执行一个命令，返回它的结果；失败打印原因（界面没有错误位置，P3 先这样）。
    fn run(&self, name: &str, args: Value) -> Option<Value> {
        self.engine.exec(name, args, &Ctx::new(Actor::User)).inspect_err(|e| eprintln!("{name} 失败：{e}")).ok()
    }

    fn op_of(out: &Value) -> Option<String> {
        out["op"].as_str().map(String::from)
    }

    /// 记下一次新的动作；新动作让"重做"作废。
    fn record(&mut self, ops: Vec<String>) {
        if !ops.is_empty() {
            self.undo.push(ops);
            self.redo.clear();
        }
    }

    /// 把这些实例各平移 delta（世界单位），一次操作。
    pub fn shift(&mut self, snap: &Snapshot, ids: &[Id], delta: [f64; 2]) {
        let moves: Vec<Value> = snap
            .instances
            .iter()
            .filter(|i| ids.contains(&i.id))
            .map(|i| json!({ "name": "move", "args": { "instance": i.id, "pos": [i.pos[0] + delta[0], i.pos[1] + delta[1]] } }))
            .collect();
        if moves.is_empty() {
            return;
        }
        let op = self.run("batch", json!({ "commands": moves })).and_then(|o| Self::op_of(&o));
        self.record(op.into_iter().collect());
    }

    /// 在世界位置 pos 建一张卡，放进离它最近的那张卡所在的区域（没有卡就放 main）。返回（节点, 实例）。
    pub fn create(&mut self, snap: &Snapshot, pos: [f64; 2]) -> Option<(Id, Id)> {
        let region = snap
            .instances
            .iter()
            .min_by(|a, b| d2(a.pos, pos).total_cmp(&d2(b.pos, pos)))
            .map_or_else(|| json!("main"), |i| json!(i.region));
        let made = self.run("create", json!({ "title": NEW_TITLE }))?;
        let node: Id = made["id"].as_str()?.parse().ok()?;
        let mut ops: Vec<String> = Self::op_of(&made).into_iter().collect();
        let placed = self.run("place", json!({ "node": node, "region": region, "pos": pos }));
        ops.extend(placed.as_ref().and_then(Self::op_of));
        self.record(ops);
        let inst = placed?["instance"].as_str()?.parse().ok()?;
        Some((node, inst))
    }

    /// 保存编辑：只发真的变了的字段。
    pub fn patch(&mut self, node: Id, title: Option<&str>, body: Option<&str>) {
        if title.is_none() && body.is_none() {
            return;
        }
        let op = self.run("patch", json!({ "node": node, "title": title, "body": body })).and_then(|o| Self::op_of(&o));
        self.record(op.into_iter().collect());
    }

    /// 撤销最近一次动作：组里的操作倒着撤。
    pub fn undo(&mut self) {
        let Some(group) = self.undo.pop() else { return };
        if group.iter().rev().all(|op| self.run("undo", json!({ "op": op })).is_some()) {
            self.redo.push(group);
        }
    }

    /// 重做最近撤销的动作：组里的操作按原顺序再做，得到的新操作成为新的一组。
    pub fn redo(&mut self) {
        let Some(group) = self.redo.pop() else { return };
        let done: Vec<String> = group.iter().map_while(|op| self.run("redo", json!({ "op": op })).and_then(|o| Self::op_of(&o))).collect();
        if done.len() == group.len() {
            self.undo.push(done);
        }
    }
}

fn d2(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
}
