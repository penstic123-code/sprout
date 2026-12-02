//! 属性查询（design/properties.md）：一组卡 → 筛选 → 排序 → 可选分组。纯函数，只读快照。
//! 表格、看板、画廊（P16）和"今天"（P14）都是它的结果换个画法；"今天"只是 settings 里一条存好的查询。

use std::cmp::Ordering;
use std::collections::HashMap;

use kb_domain::prop::{self, value, Cond, Op, Query, Value};
use kb_domain::{Id, Node, Snapshot};

/// 查询结果：卡按顺序排好；分组时每组是 (值, 卡)，组按值排，缺值的组（None）在最后。
pub struct Rows {
    pub cards: Vec<Id>,
    pub groups: Option<Vec<(Option<String>, Vec<Id>)>>,
}

/// 一张卡的字段：卡本身的键（登记在 design/properties.md「卡本身的键」）现算，其余查属性。
/// 要扫全部实例和关系的键（boards、topics）只在查询用到它时建一次表，不在每张卡上各扫一遍。
struct Fields<'a> {
    snap: &'a Snapshot,
    boards: HashMap<Id, Vec<String>>,
    topics: HashMap<Id, Vec<String>>,
}

impl<'a> Fields<'a> {
    fn new(snap: &'a Snapshot, q: &Query) -> Self {
        let uses = |key: &str| q.filter.iter().map(|c| &c.key).chain(q.sort.iter().map(|o| &o.key)).chain(&q.group).any(|k| k == key);
        let mut boards: HashMap<Id, Vec<String>> = HashMap::new();
        if uses("boards") {
            // 收回收集盒的单张卡不算在任何白板上（它的架子实例只记样式），收集盒才认得出它。
            for i in snap.instances.iter().filter(|i| !kb_domain::board::is_shelved_card(snap, i)) {
                let name = snap.regions.get(&i.region).map_or("", |r| r.name.as_str());
                let list = boards.entry(i.node).or_default();
                if !list.iter().any(|n| n == name) {
                    list.push(name.to_string());
                }
            }
        }
        let mut topics: HashMap<Id, Vec<String>> = HashMap::new();
        if uses("topics") {
            for (parent, child) in snap.member_edges() {
                if let Some(t) = snap.nodes.get(&parent).filter(|n| n.kind == crate::commands::TOPIC_KIND) {
                    topics.entry(child).or_default().push(t.title.clone());
                }
            }
        }
        Fields { snap, boards, topics }
    }

    fn get(&self, n: &Node, key: &str) -> Option<Value> {
        let list = |m: &HashMap<Id, Vec<String>>| m.get(&n.id).cloned().map(Value::List);
        match key {
            "title" => Some(Value::Text(n.title.clone())),
            "kind" => Some(Value::Text(n.kind.clone())),
            "status" => Some(Value::Text(n.status.word().into())),
            "created" => created(n.id).map(Value::Date),
            // 版本号，不是时间：只拿来排序、比大小，不和日期比。
            "updated" => self.snap.updated.get(&n.id).map(|v| Value::Number(v.to_string())),
            "boards" => list(&self.boards),
            "topics" => list(&self.topics),
            _ => prop::of(self.snap, n.id, key),
        }
    }
}

/// 创建那天（本机时区）：ULID 前 48 位是毫秒时间戳，不另存。
pub(crate) fn created(id: Id) -> Option<String> {
    let at = chrono::DateTime::from_timestamp_millis(id.millis() as i64)?;
    Some(at.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
}

/// 这些卡按创建那天（本机日期）各有几张：note_stats 和热力图都用。
pub(crate) fn per_day(ids: impl Iterator<Item = Id>) -> std::collections::HashMap<String, u64> {
    let mut out = std::collections::HashMap::new();
    for d in ids.filter_map(created) {
        *out.entry(d).or_default() += 1;
    }
    out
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
    // 条件只写了日期（如 today）就按"那一天"比：`due le today` 要把今天有时刻的卡也算进来。
    let day = match (v, want) {
        (Some(Value::Date(d)), Some(Value::Date(w))) if w.len() == 10 => Some(Value::Date(d[..10].into())),
        _ => None,
    };
    let v = day.as_ref().or(v);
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
            snap.members(pivot).collect()
        }
        None => snap.nodes.values().filter(|n| !n.status.retired()).map(|n| n.id).collect(),
    };
    let wants: Vec<Option<Value>> = q.filter.iter().map(|c| c.value.as_deref().map(|v| value(&format!(" {}", if v == "today" { today } else { v })))).collect();
    let fields = Fields::new(snap, q);
    let key = |id: &Id, k: &str| fields.get(&snap.nodes[id], k);
    ids.retain(|id| q.filter.iter().zip(&wants).all(|(c, w)| keep(c, key(id, &c.key).as_ref(), w.as_ref())));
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

/// 包含关系两个方向的邻接表，一次扫完关系建好（目标树展开、合计、往上找所属目标共用），不在每张卡上各扫一遍。
/// 只收已确认的边、没退场的子卡（同 `Snapshot::member_edges`）；子卡的先后 = 父卡 `children` 里写的先后。
#[derive(Default)]
pub struct Containment {
    pub kids: HashMap<Id, Vec<Id>>,
    pub parents: HashMap<Id, Vec<Id>>,
}

impl Containment {
    pub fn of(snap: &Snapshot) -> Self {
        let mut c = Containment::default();
        for (parent, child) in snap.member_edges() {
            c.kids.entry(parent).or_default().push(child);
            c.parents.entry(child).or_default().push(parent);
        }
        c
    }

    pub fn kids(&self, id: Id) -> &[Id] {
        self.kids.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn parents(&self, id: Id) -> &[Id] {
        self.parents.get(&id).map_or(&[], Vec::as_slice)
    }

    /// 它下面所有层的卡（不含自己），每张一次；包含成了圈也停得下。
    pub fn below(&self, id: Id) -> Vec<Id> {
        let mut seen = std::collections::HashSet::from([id]);
        let mut out = Vec::new();
        let mut todo = vec![id];
        while let Some(at) = todo.pop() {
            for &k in self.kids(at) {
                if seen.insert(k) {
                    out.push(k);
                    todo.push(k);
                }
            }
        }
        out
    }
}

/// 目标树（design/views.md「目标层级」）：根 = 结果里没有父级也在结果里的卡（按结果的先后），往下沿包含关系展开，
/// 展开到的卡不再过筛选（待办自然挂在目标下面）。先根后子，每张卡只出一次（挂在两个父下的跟第一个），返回（卡，树里的父）。
pub fn expand(c: &Containment, cards: &[Id]) -> Vec<(Id, Option<Id>)> {
    let found: std::collections::HashSet<Id> = cards.iter().copied().collect();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for &root in cards.iter().filter(|id| !c.parents(**id).iter().any(|p| found.contains(p))) {
        let mut todo = vec![(root, None)];
        while let Some((id, parent)) = todo.pop() {
            if !seen.insert(id) {
                continue;
            }
            out.push((id, parent));
            // 倒着压栈，弹出来的先后才是 children 里写的先后。
            todo.extend(c.kids(id).iter().rev().map(|&k| (k, Some(id))));
        }
    }
    out
}

/// 目标进度：它下面所有层里带 `done`（卡上叫 done_key）的卡，做完了几张、一共几张。
pub fn tally(snap: &Snapshot, c: &Containment, id: Id, done_key: &str) -> (usize, usize) {
    c.below(id).into_iter().filter_map(|k| prop::of(snap, k, done_key).map(|v| v == Value::Bool(true))).fold((0, 0), |(d, t), yes| (d + yes as usize, t + 1))
}

/// 存好的查询（`views.<名>`）加上调用时写的条件：`filter` 追加，`within`、`sort`、`group` 覆盖。命令 `query` 和视图出行共用。
pub fn resolve(settings: &crate::Settings, view: Option<&str>, over: Query) -> Result<Query, String> {
    let mut q = match view {
        Some(v) => settings.views.get(v).cloned().ok_or_else(|| format!("没有这个存好的查询：{v}"))?,
        None => Query::default(),
    };
    q.within = over.within.or(q.within);
    q.filter.extend(over.filter);
    if !over.sort.is_empty() {
        q.sort = over.sort;
    }
    q.group = over.group.or(q.group);
    Ok(q)
}
