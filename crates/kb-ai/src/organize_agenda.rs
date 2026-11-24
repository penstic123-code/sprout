//! 整理第二步的材料（design/organize.md：连接之后是去重、过时、主题）：代码挑候选，AI 只做判断。
//! - 卡片对：每张新卡（这轮开始时的草稿）取几张最近的卡（向量近邻 + 全文命中），标出标题和向量的相似度；
//! - 主题：在确认边、引用边、包含边和高把握建议边上跑社区发现（kb-graph），和已有草稿主题按重叠对上号。
//! 用户锁定（已确认）的主题，成员先从图里拿掉，所以锁定的分组不会被拆、被抢。
//! 已经记成"待确认"还没点的，不再重复提。没有材料就返回 None，不请模型。

use std::collections::{BTreeSet, HashMap, HashSet};

use kb_command::{Engine, TOPIC_KIND};
use kb_domain::{Block, Id, RelationKind, RelationStatus, Snapshot, Status};
use kb_graph::{communities, match_topics, Existing, Proposal, TopicRules};
use serde_json::{json, Value};

use crate::settings::{OrganizeSettings, PairSettings, TopicSettings};

/// 第二步开场白的第一行（下一行起是材料 JSON）；假模型靠它认出这是第二步，聊天栏只把这一行显示成淡字。
pub const HEAD: &str = "第二步：去重、过时、主题";

/// 还没点确认的"待确认"：卡片对（两头的 id）和主题成员集合，用来避免天天重提。
#[derive(Default)]
pub struct Pending {
    pairs: HashSet<BTreeSet<Id>>,
    topics: HashSet<BTreeSet<Id>>,
}

impl Pending {
    pub fn from_blocks<'a>(blocks: impl Iterator<Item = &'a Block>) -> Pending {
        let mut p = Pending::default();
        for b in blocks {
            let Block::Proposal { tool, input, accepted: false, .. } = b else { continue };
            let v: Value = serde_json::from_str(input).unwrap_or_default();
            let ids = |keys: &[&str]| keys.iter().filter_map(|k| v[*k].as_str()?.parse().ok()).collect::<BTreeSet<Id>>();
            match tool.as_str() {
                "merge" => _ = p.pairs.insert(ids(&["keep", "drop"])),
                "supersede" => _ = p.pairs.insert(ids(&["old", "new"])),
                "propose_topic" => _ = p.topics.insert(v["members"].as_array().into_iter().flatten().filter_map(|m| m.as_str()?.parse().ok()).collect()),
                _ => {}
            }
        }
        p
    }
}

pub fn build(engine: &Engine, fresh: &[Id], pending: &Pending, s: &OrganizeSettings) -> Option<String> {
    let snap = engine.store().snapshot();
    let pairs = pairs(engine, &snap, fresh, pending, &s.pairs);
    let topics = topics(&snap, pending, &s.topics);
    if pairs.is_empty() && topics.is_empty() {
        return None;
    }
    Some(format!("{HEAD}\n{}", json!({ "pairs": pairs, "topics": topics })))
}

/// 参加整理的卡：不是主题卡，没被合并或取代。
fn active(snap: &Snapshot, id: &Id) -> bool {
    snap.nodes.get(id).is_some_and(|n| n.kind != TOPIC_KIND && !n.status.retired())
}

/// 标题相似度：字的二元组的 Dice 系数（不分大小写、不看空白）；一个字的标题只比相等。
fn title_sim(a: &str, b: &str) -> f64 {
    let grams = |s: &str| {
        let c: Vec<char> = s.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
        if c.len() < 2 { c.iter().map(|x| (*x, ' ')).collect::<HashSet<_>>() } else { c.windows(2).map(|w| (w[0], w[1])).collect() }
    };
    let (x, y) = (grams(a), grams(b));
    if x.is_empty() || y.is_empty() {
        return 0.0;
    }
    2.0 * x.intersection(&y).count() as f64 / (x.len() + y.len()) as f64
}

fn pairs(engine: &Engine, snap: &Snapshot, fresh: &[Id], pending: &Pending, s: &PairSettings) -> Vec<Value> {
    let fresh_set: HashSet<Id> = fresh.iter().copied().collect();
    let mut out = Vec::new();
    for &n in fresh.iter().filter(|n| active(snap, n)) {
        let me = &snap.nodes[&n];
        let near: HashMap<Id, f32> = engine.store().similar(n, s.per_card * 2).unwrap_or_default().into_iter().collect();
        let text = engine.store().search(&me.title, s.per_card * 2).unwrap_or_default();
        let mut seen = HashSet::from([n]);
        let mut ranked: Vec<Id> = near.keys().copied().collect();
        ranked.sort_by(|a, b| near[b].total_cmp(&near[a]).then(a.cmp(b)));
        let picks = ranked
            .into_iter()
            .chain(text)
            .filter(|o| seen.insert(*o) && active(snap, o))
            // 两张都是新卡时只从 id 小的那头列一次。
            .filter(|o| !fresh_set.contains(o) || n < *o)
            .filter(|o| !pending.pairs.contains(&BTreeSet::from([n, *o])))
            .take(s.per_card);
        for o in picks {
            let other = &snap.nodes[&o];
            let (t, v) = (title_sim(&me.title, &other.title), near.get(&o).copied());
            let likely = t >= s.dup_title && v.is_none_or(|v| v >= s.dup_vector);
            out.push(json!({ "new": n, "new_title": me.title, "old": o, "old_title": other.title, "title_sim": (t * 100.0).round() / 100.0, "vector_sim": v, "likely_duplicate": likely }));
        }
    }
    out
}

fn topics(snap: &Snapshot, pending: &Pending, s: &TopicSettings) -> Vec<Value> {
    let contains = |t: Id| snap.relations.iter().filter(move |r| r.from == t && r.kind == RelationKind::Contains).map(|r| r.to);
    let all_topics = snap.nodes.values().filter(|n| n.kind == TOPIC_KIND && !n.status.retired());
    let locked: HashSet<Id> = all_topics.clone().filter(|t| t.status == Status::Confirmed).flat_map(|t| contains(t.id)).collect();
    let nodes: Vec<Id> = snap.nodes.keys().copied().filter(|id| active(snap, id) && !locked.contains(id)).collect();
    let inside: HashSet<Id> = nodes.iter().copied().collect();
    let edges: Vec<(Id, Id, f64)> = snap
        .relations
        .iter()
        .filter(|r| inside.contains(&r.from) && inside.contains(&r.to))
        .filter_map(|r| match r.status {
            RelationStatus::Confirmed => Some((r.from, r.to, 1.0)),
            RelationStatus::Suggested if r.confidence() >= s.suggested_min => Some((r.from, r.to, r.confidence() as f64)),
            _ => None,
        })
        .collect();
    let clusters = communities(&nodes, &edges, s.resolution);
    let mut drafts: Vec<Existing> = all_topics.filter(|t| t.status == Status::Draft).map(|t| Existing { id: t.id, members: contains(t.id).filter(|m| inside.contains(m)).collect() }).collect();
    drafts.sort_by_key(|e| e.id);
    let rules = TopicRules { min_size: s.min_size, keep: s.keep, rewrite: s.rewrite };
    let card = |id: &Id| json!({ "id": id, "title": snap.nodes[id].title });
    match_topics(&clusters, &drafts, &rules)
        .into_iter()
        .filter_map(|p| {
            let (topic, members) = match p {
                Proposal::New { members } => (None, members),
                Proposal::Update { topic, members } => (Some(topic), members),
            };
            if pending.topics.contains(&members.iter().copied().collect()) {
                return None;
            }
            let title = topic.map(|t| snap.nodes[&t].title.clone());
            Some(json!({ "topic": topic, "title": title, "members": members.iter().map(card).collect::<Vec<_>>() }))
        })
        .collect()
}
