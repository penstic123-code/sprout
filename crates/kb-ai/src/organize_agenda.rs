//! 整理第二步的材料（design/organize.md：连接之后是去重、过时、主题）：代码挑候选，AI 只做判断。
//! - 卡片对：每张新卡（这轮开始时的草稿）取几张最近的卡（向量近邻 + 全文命中），标出标题和向量的相似度；
//! - 主题：多层枢纽（pivot_map.rs，space.md 枢纽怎么来）里新长出、或者成员变了的枢纽，和已有草稿主题按重叠对上号。
//! 用户的枢纽（已确认的主题、手建的包含）在分组时就固定，这里不提。
//! 已经记成"待确认"还没点的，不再重复提。没有材料就返回 None，不请模型。

use std::collections::{BTreeSet, HashMap, HashSet};

use kb_command::{Engine, TOPIC_KIND};
use kb_domain::{Block, Id, RelationKind, Snapshot, Status};
use kb_graph::{match_topics, Existing, Member, Proposal, TopicRules};
use serde_json::{json, Value};

use crate::pivot_map::{self, active};
use crate::settings::{OrganizeSettings, PairSettings, PivotSettings, TopicSettings};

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

pub fn build(engine: &Engine, fresh: &[Id], pending: &Pending, s: &OrganizeSettings, p: &PivotSettings) -> Option<String> {
    let snap = engine.store().snapshot();
    let pairs = pairs(engine, &snap, fresh, pending, &s.pairs);
    let topics = topics(&snap, pending, &s.topics, p);
    if pairs.is_empty() && topics.is_empty() {
        return None;
    }
    Some(format!("{HEAD}\n{}", json!({ "pairs": pairs, "topics": topics })))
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

/// 每个枢纽一条提议：新的主题枢纽（AI 起名）、新的中心卡枢纽（`hub`：这张卡自己收下其余成员）、草稿主题成员变化太大。
/// 下属里有还没建出来的新枢纽，就等下属确认后下一轮再提：一天往上长一层，提议里只出现已有的 id。
/// 拆分：草稿主题比一框大，分组时已经被拆成几块（最大的一块留旧 id，其余是新的）。成员数不超过 `[pivot] split_at` 就让它大着，
/// 这几块都不提；超过了才提，每块带 `split_of`（原主题 id），留旧 id 的那块一定提成"改成员"（不看 `[organize.topics]` 的迟滞），
/// 这样旧主题收窄、新块各自成题，用户接受哪几条就拆哪几块。
fn topics(snap: &Snapshot, pending: &Pending, s: &TopicSettings, p: &PivotSettings) -> Vec<Value> {
    let map = pivot_map::build(snap, p);
    let draft = |id: &Id| snap.nodes.get(id).is_some_and(|n| n.kind == TOPIC_KIND && n.status == Status::Draft);
    let contains = |t: Id| snap.relations.iter().filter(move |r| r.from == t && r.kind == RelationKind::Contains).map(|r| r.to);
    let mut drafts: Vec<Existing> = snap.nodes.values().filter(|n| draft(&n.id)).map(|t| Existing { id: t.id, members: contains(t.id).collect() }).collect();
    drafts.sort_by_key(|e| e.id);
    let sets: Vec<BTreeSet<Id>> = drafts.iter().map(|e| e.members.iter().copied().collect()).collect();

    let mut found: Vec<(Vec<Id>, Option<Id>, Option<usize>)> = Vec::new();
    let mut hubs: HashMap<BTreeSet<Id>, Id> = HashMap::new();
    for pv in map.pivots.iter().filter(|pv| pv.old.is_none_or(|o| draft(&o))) {
        let Some(mut members) = pv.members.iter().map(|m| match m { Member::Card(c) => Some(*c), Member::Pivot(q) => map.pivots[*q].old }).collect::<Option<Vec<Id>>>() else { continue };
        members.sort();
        if let (None, Some(c)) = (pv.old, pv.centre) {
            hubs.insert(members.iter().copied().collect(), c);
        }
        found.push((members, pv.old, None));
    }
    // 拆出来的新块：成员是某个草稿主题成员的真子集（旧枢纽的成员留给它认领，别处不会长出这样的组）。
    for (members, _, from) in found.iter_mut().filter(|f| f.1.is_none()) {
        let set: BTreeSet<Id> = members.iter().copied().collect();
        *from = sets.iter().position(|d| set.len() < d.len() && set.is_subset(d));
    }
    let split_drafts: HashSet<usize> = found.iter().filter_map(|f| f.2).collect();
    for (_, old, from) in found.iter_mut().filter(|f| f.1.is_some()) {
        *from = drafts.iter().position(|d| Some(d.id) == *old).filter(|k| split_drafts.contains(k));
    }
    // 没超过 split_at 的拆分不提；超过的留下，记着出自哪个主题。
    let mut clusters: Vec<Vec<Id>> = Vec::new();
    let mut split_of: HashMap<BTreeSet<Id>, Id> = HashMap::new();
    let mut kept: HashMap<Id, Vec<Id>> = HashMap::new();
    for (members, old, from) in found {
        if let Some(k) = from {
            if drafts[k].members.len() <= p.split_at {
                continue;
            }
            split_of.insert(members.iter().copied().collect(), drafts[k].id);
            if old.is_some() {
                kept.insert(drafts[k].id, members.clone());
            }
        }
        clusters.push(members);
    }
    let rules = TopicRules { min_size: p.min_size, keep: s.keep, rewrite: s.rewrite };
    let mut proposals = match_topics(&clusters, &drafts, &rules);
    for (d, members) in kept {
        if !proposals.iter().any(|q| matches!(q, Proposal::Update { topic, .. } if *topic == d)) {
            proposals.push(Proposal::Update { topic: d, members });
        }
    }
    let card = |id: &Id| json!({ "id": id, "title": snap.nodes[id].title });
    proposals
        .into_iter()
        .filter_map(|p| {
            let (topic, members) = match p {
                Proposal::New { members } => (None, members),
                Proposal::Update { topic, members } => (Some(topic), members),
            };
            let from = split_of.get(&members.iter().copied().collect()).copied();
            let hub = topic.is_none().then(|| hubs.get(&members.iter().copied().collect()).copied()).flatten();
            // 中心卡自己不算成员（它收下其余的）。
            let members: Vec<Id> = members.into_iter().filter(|m| Some(*m) != hub).collect();
            if pending.topics.contains(&members.iter().copied().collect()) {
                return None;
            }
            let title = topic.map(|t| snap.nodes[&t].title.clone());
            Some(json!({ "topic": topic, "title": title, "hub": hub.map(|h| card(&h)), "split_of": from, "members": members.iter().map(card).collect::<Vec<_>>() }))
        })
        .collect()
}
