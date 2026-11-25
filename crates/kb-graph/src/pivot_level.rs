//! 多层枢纽的一层（design/space.md 枢纽怎么来）：在当前最上层的"东西"（卡或下一层的枢纽）上分组。
//! 顺序固定：旧枢纽先认领自己的成员 → 剩下的自由东西做社区发现 → 太挤的拆开 → 太小的并进最亲的组 → 新组找中心。
//! 旧组只拆不重组，新东西只往旧组里并或自成新组，所以每天加几张卡不会把旧枢纽洗牌。

use std::collections::{BTreeMap, HashMap};

use kb_domain::Id;

use crate::community::partition;
use crate::pivots::PivotRules;

/// 社区发现分不开一个太挤的组时，分辨率翻倍再试的次数。再分不开说明它内部就是一团（比如全连通），
/// 就让它大着：框的大小由内容决定，不设硬上限（space.md 规则 9）。
const DOUBLINGS: usize = 6;

pub(crate) struct Group {
    /// 这一层的东西（下标）。
    pub items: Vec<usize>,
    /// 认回的旧枢纽 id。
    pub old: Option<Id>,
    /// 中心卡（这一层的下标）：有它就是"连接多的卡当枢纽"，没有就是主题枢纽。
    pub centre: Option<usize>,
    /// 用户的（已确认的）：不拆、不并、不往里加。
    pub fixed: bool,
    /// 这一组是从哪个旧枢纽拆出来的（留旧 id 的那块也算）。
    pub split_from: Option<Id>,
}

/// `adj` 是这一层的图；`seeded` 是旧枢纽认领好的组；`free` 是可以自由分组的东西；
/// `cluster` 为假时只放旧组、不新分（最上层已经一屏放得下）。`card` 说某个东西是不是卡（只有卡能当中心）。
pub(crate) fn step(adj: &[BTreeMap<usize, f64>], seeded: Vec<Group>, free: &[usize], cluster: bool, card: &dyn Fn(usize) -> bool, r: &PivotRules) -> Vec<Group> {
    let mut groups = Vec::new();
    for g in seeded {
        if g.fixed || g.items.len() <= r.split_at {
            groups.push(g);
            continue;
        }
        // 太挤的旧组拆开：最大的一块留旧名字和中心，其余是新组。
        let mut parts = split(adj, g.items, r);
        parts.sort_by_key(|p| std::cmp::Reverse(p.len()));
        let split_from = g.old.filter(|_| parts.len() > 1);
        for (k, items) in parts.into_iter().enumerate() {
            let keep = k == 0;
            let centre = g.centre.filter(|c| keep && items.contains(c));
            groups.push(Group { items, old: if keep { g.old } else { None }, centre, fixed: false, split_from });
        }
    }
    if cluster && !free.is_empty() {
        for p in partition(&induced(adj, free), r.resolution) {
            for items in split(adj, p.into_iter().map(|i| free[i]).collect(), r) {
                groups.push(Group { items, old: None, centre: None, fixed: false, split_from: None });
            }
        }
    }
    merge_tiny(adj, &mut groups, r);
    for g in groups.iter_mut().filter(|g| g.old.is_none()) {
        g.centre = centre(adj, &g.items, card, r);
    }
    groups
}

/// `items` 围成的子图，下标重新编成 0..items.len()。
fn induced(adj: &[BTreeMap<usize, f64>], items: &[usize]) -> Vec<BTreeMap<usize, f64>> {
    let at: HashMap<usize, usize> = items.iter().enumerate().map(|(k, i)| (*i, k)).collect();
    items.iter().map(|i| adj[*i].iter().filter_map(|(j, w)| Some((*at.get(j)?, *w))).collect()).collect()
}

/// 比一框放得下的多就在子图上再做社区发现，一直拆到放得下（或拆不动）。
fn split(adj: &[BTreeMap<usize, f64>], items: Vec<usize>, r: &PivotRules) -> Vec<Vec<usize>> {
    if items.len() <= r.frame {
        return vec![items];
    }
    let sub = induced(adj, &items);
    let mut res = r.resolution;
    for _ in 0..=DOUBLINGS {
        let parts = partition(&sub, res);
        if parts.len() > 1 {
            return parts.into_iter().flat_map(|p| split(adj, p.into_iter().map(|k| items[k]).collect(), r)).collect();
        }
        res *= 2.0;
    }
    vec![items]
}

/// 少于 `min_size` 的组（新卡、零散的几张）并进连得最紧、并了还放得下的大组；没有就散开，
/// 散开的东西原样进上一层。用户的组不收别人，也不会被并走。
fn merge_tiny(adj: &[BTreeMap<usize, f64>], groups: &mut Vec<Group>, r: &PivotRules) {
    let big = |g: &Group| g.fixed || g.items.len() >= r.min_size;
    let mut owner: HashMap<usize, usize> = HashMap::new();
    for (k, g) in groups.iter().enumerate().filter(|(_, g)| big(g) && !g.fixed) {
        g.items.iter().for_each(|i| _ = owner.insert(*i, k));
    }
    let tiny: Vec<usize> = (0..groups.len()).filter(|k| !big(&groups[*k])).collect();
    for t in &tiny {
        let mut link: BTreeMap<usize, f64> = BTreeMap::new();
        for i in &groups[*t].items {
            for (j, w) in &adj[*i] {
                if let Some(&k) = owner.get(j) {
                    *link.entry(k).or_default() += w;
                }
            }
        }
        let room = |k: &usize| groups[*k].items.len() + groups[*t].items.len() <= r.frame;
        let best = link.into_iter().filter(|(k, _)| room(k)).max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
        if let Some((k, _)) = best {
            let moved = std::mem::take(&mut groups[*t].items);
            moved.iter().for_each(|i| _ = owner.insert(*i, k));
            groups[k].items.extend(moved);
            groups[k].items.sort();
        }
    }
    let mut k = 0;
    groups.retain(|_| {
        k += 1;
        !tiny.contains(&(k - 1))
    });
}

/// 中心规则：组不小于 `hub_min`，里面有一张卡和其余成员里至少 `hub_share` 的比例直接相连，而且连得比谁都多（唯一的最多），它就是中心。
fn centre(adj: &[BTreeMap<usize, f64>], items: &[usize], card: &dyn Fn(usize) -> bool, r: &PivotRules) -> Option<usize> {
    let (others, share) = (items.len().saturating_sub(1), r.hub_share);
    if items.len() < r.hub_min {
        return None;
    }
    let mut ranked: Vec<(usize, usize)> = items.iter().filter(|i| card(**i)).map(|i| (items.iter().filter(|j| adj[*i].contains_key(j)).count(), *i)).collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let (top, id) = *ranked.first()?;
    let clear = ranked.get(1).is_none_or(|second| second.0 < top);
    (clear && top as f64 >= share * others as f64).then_some(id)
}
