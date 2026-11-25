//! 从快照搭多层枢纽（design/space.md 枢纽怎么来）：哪些卡参加、边怎么算亲近、哪些是旧枢纽，都在这里定，
//! 分组本身交给 kb-graph。整理的主题提议（organize_agenda.rs）和命令行导出（`kb <库> pivots`）用的是同一份。
//! 旧枢纽两种：主题卡（草稿的可以被整理改，已确认的是用户锁定）、用包含关系收着别的卡的普通卡（用户手建，不动）。

use std::collections::{BTreeMap, HashSet};

use kb_command::TOPIC_KIND;
use kb_domain::{Id, Relation, RelationKind, RelationStatus, Snapshot, Status};
use kb_graph::{pivots, Pivot, PivotRules, Seed};

use crate::settings::PivotSettings;

pub struct PivotMap {
    /// 参加分组的卡。
    pub cards: Vec<Id>,
    /// 亲近（无向，带权）。
    pub edges: Vec<(Id, Id, f64)>,
    pub pivots: Vec<Pivot>,
}

/// 参加整理的卡：不是主题卡，没被合并或取代。
pub(crate) fn active(snap: &Snapshot, id: &Id) -> bool {
    snap.nodes.get(id).is_some_and(|n| n.kind != TOPIC_KIND && !n.status.retired())
}

fn live_topic(snap: &Snapshot, id: &Id) -> bool {
    snap.nodes.get(id).is_some_and(|n| n.kind == TOPIC_KIND && !n.status.retired())
}

/// 一条关系算多亲近：已确认的、把握够的建议；空间父级只是摆放，不算。
pub fn affinity(r: &Relation, s: &PivotSettings) -> Option<f64> {
    match r.status {
        _ if r.kind == RelationKind::SpatialParent => None,
        RelationStatus::Confirmed => Some(s.confirmed),
        RelationStatus::Suggested if r.confidence() >= s.suggested_min => Some(s.suggested * r.confidence() as f64),
        _ => None,
    }
}

pub fn build(snap: &Snapshot, s: &PivotSettings) -> PivotMap {
    let mut cards: Vec<Id> = snap.nodes.keys().copied().filter(|id| active(snap, id)).collect();
    cards.sort();
    let card_set: HashSet<Id> = cards.iter().copied().collect();
    // 包含关系：谁收着谁（只算还在的卡和主题；拒绝了的不算）。
    let mut contains: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    for r in snap.relations.iter().filter(|r| r.kind == RelationKind::Contains && r.status == RelationStatus::Confirmed) {
        if (card_set.contains(&r.from) || live_topic(snap, &r.from)) && (card_set.contains(&r.to) || live_topic(snap, &r.to)) {
            contains.entry(r.from).or_default().push(r.to);
        }
    }
    let seeds: Vec<Seed> = contains
        .iter()
        .map(|(id, members)| Seed { id: *id, members: members.clone(), fixed: !(live_topic(snap, id) && snap.nodes[id].status == Status::Draft) })
        .collect();
    let mut edges: Vec<(Id, Id, f64)> = snap
        .relations
        .iter()
        .filter(|r| card_set.contains(&r.from) && card_set.contains(&r.to))
        .filter_map(|r| Some((r.from, r.to, affinity(r, s)?)))
        .collect();
    // 同在一个主题里的卡两两亲近一点（主题不大于一框，两两的数目有限）。
    for (t, members) in contains.iter().filter(|(t, _)| live_topic(snap, t)) {
        let inside: Vec<Id> = members.iter().copied().filter(|m| card_set.contains(m) && m != t).collect();
        for (i, a) in inside.iter().enumerate() {
            edges.extend(inside[i + 1..].iter().map(|b| (*a, *b, s.same_topic)));
        }
    }
    let rules = PivotRules { frame: s.frame, split_at: s.split_at, screen: s.screen, min_size: s.min_size, hub_share: s.hub_share, hub_min: s.hub_min, top_min: s.top_min, resolution: s.resolution };
    let pivots = pivots(&cards, &edges, &seeds, &rules);
    PivotMap { cards, edges, pivots }
}
