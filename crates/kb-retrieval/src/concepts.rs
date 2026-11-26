//! 隐藏联系的找卡对（design/organize.md「找卡对」）：只从这轮写了概念的卡出发，找"概念近、正文远"的跨区域卡。
//! 概念比对走 `nearest`；正文只对过了概念关的候选卡直接算最大点积，不对全库排序。纯函数：索引、快照、参数都由调用方给。

use std::collections::{HashMap, HashSet};

use kb_domain::{Concept, HiddenPair, HiddenQuery, Id, Snapshot};

use crate::{flat::Flat, nearest::{nearest, Nearest}};

/// 两张卡正文块之间最大的点积（向量已归一）；有一张没有向量就当 0（不算像）。
fn body_sim(a: &[Vec<f32>], b: &[Vec<f32>]) -> f32 {
    a.iter().flat_map(|x| b.iter().map(move |y| x.iter().zip(y).map(|(p, q)| p * q).sum::<f32>())).reduce(f32::max).unwrap_or(0.0)
}

/// `body_vecs`：取一张卡的正文块向量。由调用方给，每次只在取的那一下拿索引锁，找卡对的全程不占锁。
pub fn pairs(concepts: Vec<Concept>, snap: &Snapshot, body_vecs: &dyn Fn(Id) -> Vec<Vec<f32>>, sources: &[Id], q: &HiddenQuery) -> Vec<HiddenPair> {
    let mut index = Flat::default();
    let mut vecs: HashMap<Id, Vec<Vec<f32>>> = HashMap::new();
    let mut texts: HashMap<Id, Vec<String>> = HashMap::new();
    for c in concepts {
        texts.entry(c.node).or_default().push(c.text);
        if let Some(v) = c.vec {
            index.put(c.node, c.slot as u32, v.clone());
            vecs.entry(c.node).or_default().push(v);
        }
    }
    // 每张卡所在的最近一层：框的实例，没有框就是白板；还没放上白板的卡没有位置，不算同一处。
    let mut home: HashMap<Id, Id> = HashMap::new();
    for i in &snap.instances {
        home.entry(i.node).or_insert_with(|| i.parent.unwrap_or(i.region));
    }
    let linked: HashSet<(Id, Id)> = snap.relations.iter().flat_map(|r| [(r.from, r.to), (r.to, r.from)]).collect();
    let live = |id: Id| snap.nodes.get(&id).is_some_and(|n| !n.status.retired());
    let cross = |a: Id, b: Id| {
        let same_home = home.get(&a).is_some_and(|h| home.get(&b) == Some(h));
        let same_topic = snap.parents(a).any(|p| snap.parents(b).any(|o| o == p));
        !same_home && !same_topic
    };

    let mut taken: HashSet<(Id, Id)> = HashSet::new();
    let mut out = Vec::new();
    for &from in sources.iter().filter(|&&s| live(s)) {
        let Some(mine) = vecs.get(&from) else { continue };
        // k 取全部有概念的卡：不在这里截断，过滤完再留 per_card。
        let near = nearest(&index, mine, vecs.len(), from);
        let my_body = body_vecs(from);
        let mut cand: Vec<(Id, f32)> = near
            .into_iter()
            .filter(|&(to, c)| c >= q.concept_min && live(to) && !linked.contains(&(from, to)) && cross(from, to))
            .filter_map(|(to, c)| {
                let b = body_sim(&my_body, &body_vecs(to));
                (b <= q.body_max).then_some((to, c - b))
            })
            .collect();
        cand.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        // 两张都是出发卡的同一对只留一次。
        let kept = cand.into_iter().map(|c| c.0).filter(|&to| taken.insert((from.min(to), from.max(to)))).take(q.per_card);
        out.extend(kept.map(|to| HiddenPair { from, to, from_concepts: texts[&from].clone(), to_concepts: texts[&to].clone() }));
    }
    out
}
