//! 属性查询（design/properties.md）：一组卡 → 筛选 → 排序 → 可选分组。纯函数，只读快照。
//! 表格、看板、画廊（P16）和"今天"（P14）都是它的结果换个画法；"今天"只是 settings 里一条存好的查询。

use std::cmp::Ordering;

use kb_domain::{Id, Node, RelationKind, Snapshot};
use serde::Deserialize;

use crate::props::{value, Value};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Query {
    /// 只看这张枢纽卡的成员（`children`）；不写就是所有没退场的卡。
    #[serde(default)]
    pub within: Option<String>,
    /// 都满足才留下。
    #[serde(default)]
    pub filter: Vec<Cond>,
    /// 依次比较；缺这个属性的排最后。最后按标题。
    #[serde(default)]
    pub sort: Vec<Order>,
    /// 看板：按这个属性的值分列（列表值的卡在每一项的列里都出现）。
    #[serde(default)]
    pub group: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Cond {
    pub key: String,
    pub op: Op,
    /// 写法和 frontmatter 一样，按同样的规则认类型；`today` 是今天的日期。
    #[serde(default)]
    pub value: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    Eq,
    /// 不等于；缺这个属性也算（"没做完" = `done ne true`）。
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// 列表里有这一项，或文字里含这段。
    Has,
    Exists,
    Missing,
}

pub const OPS: &[&str] = &["eq", "ne", "lt", "le", "gt", "ge", "has", "exists", "missing"];

#[derive(Clone, Debug, Deserialize)]
pub struct Order {
    pub key: String,
    #[serde(default)]
    pub desc: bool,
}

/// 查询结果：卡按顺序排好；分组时每组是 (值, 卡)，组按值排，缺值的组（None）在最后。
pub struct Rows {
    pub cards: Vec<Id>,
    pub groups: Option<Vec<(Option<String>, Vec<Id>)>>,
}

/// 一张卡的一个字段：title、kind、status 是卡本身的，其余查属性。
pub fn field(snap: &Snapshot, n: &Node, key: &str) -> Option<Value> {
    match key {
        "title" => Some(Value::Text(n.title.clone())),
        "kind" => Some(Value::Text(n.kind.clone())),
        "status" => Some(Value::Text(n.status.word().into())),
        _ => snap.props.get(&n.id)?.iter().find(|(k, _)| k == key).map(|(_, raw)| value(raw)),
    }
}

/// 同类才比；日期和文字都按字面比（ISO 日期字面序就是时间序）。
fn compare(a: &Value, b: &Value) -> Option<Ordering> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.parse::<f64>().ok()?.partial_cmp(&y.parse::<f64>().ok()?),
        (Value::Bool(x), Value::Bool(y)) => Some(x.cmp(y)),
        (Value::Text(x) | Value::Date(x), Value::Text(y) | Value::Date(y)) => Some(x.cmp(y)),
        (Value::List(x), Value::List(y)) => Some(x.cmp(y)),
        _ => None,
    }
}

fn keep(c: &Cond, v: Option<&Value>, want: Option<&Value>) -> bool {
    let ord = || v.zip(want).and_then(|(v, w)| compare(v, w));
    match c.op {
        Op::Exists => v.is_some(),
        Op::Missing => v.is_none(),
        Op::Eq => ord() == Some(Ordering::Equal),
        Op::Ne => ord() != Some(Ordering::Equal),
        Op::Lt => ord() == Some(Ordering::Less),
        Op::Le => matches!(ord(), Some(Ordering::Less | Ordering::Equal)),
        Op::Gt => ord() == Some(Ordering::Greater),
        Op::Ge => matches!(ord(), Some(Ordering::Greater | Ordering::Equal)),
        Op::Has => match (v, want.map(|w| w.words().concat())) {
            (Some(Value::List(l)), Some(w)) => l.contains(&w),
            (Some(Value::Text(t)), Some(w)) => t.contains(&w),
            _ => false,
        },
    }
}

/// `today` 是 `YYYY-MM-DD`（调用方给，规则里不读时钟）。
pub fn run(snap: &Snapshot, q: &Query, today: &str) -> Result<Rows, String> {
    let mut ids: Vec<Id> = match &q.within {
        Some(p) => {
            let pivot = crate::notes::node_id(snap, p)?;
            snap.relations.iter().filter(|r| r.from == pivot && r.kind == RelationKind::Contains).map(|r| r.to).filter(|id| snap.nodes.get(id).is_some_and(|n| !n.status.retired())).collect()
        }
        None => snap.nodes.values().filter(|n| !n.status.retired()).map(|n| n.id).collect(),
    };
    let wants: Vec<Option<Value>> = q.filter.iter().map(|c| c.value.as_deref().map(|v| value(&format!(" {}", if v == "today" { today } else { v })))).collect();
    ids.retain(|id| q.filter.iter().zip(&wants).all(|(c, w)| keep(c, field(snap, &snap.nodes[id], &c.key).as_ref(), w.as_ref())));
    let key = |id: &Id, k: &str| field(snap, &snap.nodes[id], k);
    // 每张卡的排序键先算好一次，比较时不再反复认类型。
    let mut rows: Vec<(Id, Vec<Option<Value>>)> = ids.iter().map(|id| (*id, q.sort.iter().map(|o| key(id, &o.key)).collect())).collect();
    rows.sort_by(|(a, ka), (b, kb)| {
        q.sort
            .iter()
            .zip(ka.iter().zip(kb))
            .map(|(o, pair)| match pair {
                (Some(x), Some(y)) => compare(x, y).map_or(Ordering::Equal, |c| if o.desc { c.reverse() } else { c }),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            })
            .find(|c| c.is_ne())
            .unwrap_or_else(|| snap.nodes[a].title.cmp(&snap.nodes[b].title).then(a.cmp(b)))
    });
    let ids: Vec<Id> = rows.into_iter().map(|(id, _)| id).collect();
    let groups = q.group.as_ref().map(|g| {
        let mut out: Vec<(Option<String>, Vec<Id>)> = Vec::new();
        for id in &ids {
            let words = key(id, g).map(|v| v.words()).unwrap_or_default();
            let words: Vec<Option<String>> = if words.is_empty() { vec![None] } else { words.into_iter().map(Some).collect() };
            for w in words {
                match out.iter_mut().find(|(k, _)| *k == w) {
                    Some((_, list)) => list.push(*id),
                    None => out.push((w, vec![*id])),
                }
            }
        }
        // 缺值的组在最后，其余按值的字面序。
        out.sort_by(|(a, _), (b, _)| a.is_none().cmp(&b.is_none()).then(a.cmp(b)));
        out
    });
    Ok(Rows { cards: ids, groups })
}
