//! batch：几个命令合成一次操作，全成或全不成。
//! 按顺序在一份工作快照上 plan：每步的改动先并进工作快照，后面的命令就能看到前面新建的节点、区域。
//! 后面的参数里写 `"$N"`（N 从 0 起）就是第 N 步结果里的 `id`，所以一次 batch 能先建、再放、再连线。
//! 每一步都过和顶层同一道权限（`crate::admit`）；raw、读存储的命令和 batch 自己不能放进来（`Traits::composable`）。
//! 同一个对象被改了几次，最后折成一条改动（取第一次的改前、最后一次的改后），保持"一次操作每个对象一条"。

use kb_domain::{Change, Key};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, commands::find};

pub struct Batch;

#[derive(Deserialize)]
struct Step {
    name: String,
    #[serde(default)]
    args: Value,
}

#[derive(Deserialize)]
struct Args {
    commands: Vec<Step>,
}

/// 把参数里的 `"$N"` 换成第 N 步结果的 id。
fn resolve(v: Value, outputs: &[Value]) -> Result<Value, String> {
    Ok(match v {
        Value::String(s) => match s.strip_prefix('$').and_then(|n| n.parse::<usize>().ok()) {
            Some(n) => outputs.get(n).and_then(|o| o.get("id")).cloned().ok_or_else(|| format!("{s} 没有可用的 id"))?,
            None => Value::String(s),
        },
        Value::Array(a) => Value::Array(a.into_iter().map(|x| resolve(x, outputs)).collect::<Result<_, _>>()?),
        Value::Object(m) => Value::Object(m.into_iter().map(|(k, x)| Ok((k, resolve(x, outputs)?))).collect::<Result<_, String>>()?),
        other => other,
    })
}

/// 同一个对象的几条改动折成一条；改前改后都为空（建了又删）的整条去掉。
fn fold(changes: Vec<Change>) -> Vec<Change> {
    let mut out: Vec<Change> = Vec::new();
    let mut at: Vec<Key> = Vec::new();
    for ch in changes {
        let key = ch.key();
        match at.iter().position(|k| *k == key) {
            Some(i) => out[i] = merge(&out[i], ch),
            None => {
                at.push(key);
                out.push(ch);
            }
        }
    }
    out.retain(|c| *c != c.inverse());
    out
}

fn merge(first: &Change, last: Change) -> Change {
    match (first.clone(), last) {
        (Change::Note { before, .. }, Change::Note { after, .. }) => Change::Note { before, after },
        (Change::Instance { before, .. }, Change::Instance { after, .. }) => Change::Instance { before, after },
        (Change::Region { before, .. }, Change::Region { after, .. }) => Change::Region { before, after },
        (Change::Session { before, .. }, Change::Session { after, .. }) => Change::Session { before, after },
        (Change::Message { before, .. }, Change::Message { after, .. }) => Change::Message { before, after },
        (Change::Component { before, .. }, Change::Component { after, .. }) => Change::Component { before, after },
        (Change::Stroke { before, .. }, Change::Stroke { after, .. }) => Change::Stroke { before, after },
        (Change::Review { before, .. }, Change::Review { after, .. }) => Change::Review { before, after },
        (Change::Bend { before, .. }, Change::Bend { after, .. }) => Change::Bend { before, after },
        _ => unreachable!("同一个 key 必是同一种改动"),
    }
}

impl Command for Batch {
    fn name(&self) -> &'static str {
        "batch"
    }

    fn traits(&self) -> Traits {
        Traits { compound: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("把多个命令合成一次操作，要么全成要么全不成；按顺序执行，后面的步骤看得到前面新建的卡。args 里写 \"$N\" 表示第 N 步（从 0 起）结果里的 id。", &[("commands", array("步骤列表，每步 { name, args }", obj("一步", &[("name", string("命令名")), ("args", json!({ "type": "object", "description": "该命令的参数", crate::schema::ARGS_MARK: true }))], &["name"])))], &["commands"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let mut work = cx.snap.clone();
        let mut changes = Vec::new();
        let mut outputs = Vec::new();
        for s in a.commands {
            let cmd = find(&s.name).filter(|c| c.traits().composable()).ok_or_else(|| format!("批量里不能用命令：{}", s.name))?;
            crate::admit(cmd, cx.ctx).map_err(|e| format!("第 {} 步：{e}", outputs.len()))?;
            let args = resolve(s.args, &outputs)?;
            crate::schema::validate(&cmd.schema(), &args).map_err(|e| format!("第 {} 步（{}）：{e}", outputs.len(), s.name))?;
            let p = cmd.plan(&Cx { snap: &work, ..*cx }, args)?;
            p.changes.iter().for_each(|c| work.apply(c));
            changes.extend(p.changes);
            outputs.push(p.output);
        }
        Ok(Plan::write(fold(changes), json!({ "results": outputs })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kb_domain::{Component, Id, Stroke};

    fn comp(x: f64) -> Component {
        Component { id: Id(1), kind: "progress".into(), region: Id(2), parent: None, pos: [x, 0.0], size: None, data: String::new() }
    }

    fn stroke(y: f64) -> Stroke {
        Stroke::new(Id(3), Id(2), "pen", vec![[0.0, y, 1.0]])
    }

    /// 同一组件、同一笔在一个 batch 里各改两次：折成一条，改前是第一次的、改后是最后一次的，所以撤销回到原样。
    #[test]
    fn fold_same_component_and_stroke_twice() {
        let changes = vec![
            Change::Component { before: Some(comp(0.0)), after: Some(comp(1.0)) },
            Change::Stroke { before: Some(stroke(0.0)), after: Some(stroke(1.0)) },
            Change::Component { before: Some(comp(1.0)), after: Some(comp(2.0)) },
            Change::Stroke { before: Some(stroke(1.0)), after: Some(stroke(2.0)) },
        ];
        let out = fold(changes);
        assert_eq!(out, vec![
            Change::Component { before: Some(comp(0.0)), after: Some(comp(2.0)) },
            Change::Stroke { before: Some(stroke(0.0)), after: Some(stroke(2.0)) },
        ]);
        assert_eq!(out[0].inverse(), Change::Component { before: Some(comp(2.0)), after: Some(comp(0.0)) });
    }
}
