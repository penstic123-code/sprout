//! 多层枢纽（design/space.md 枢纽怎么来）：一个动作重复——在当前最上层上分组（pivot_level.rs），
//! 每组当成一个东西、边按组加总，再分一次，直到最上层一屏放得下、或者收不动为止。层数随卡数自然变多。
//! 旧枢纽（`Seed`）每层先认领自己的成员，下层的旧枢纽先认，所以加卡不洗牌；用户的枢纽（fixed）不拆不并。
//! 纯函数：id 和带权边进，枢纽树出；用哪些边、权重多少由调用方按 `[pivot]` 设置决定。

use std::collections::{BTreeMap, HashMap, HashSet};

use kb_domain::Id;

use crate::pivot_level::{step, Group};

#[derive(Clone, Debug)]
pub struct PivotRules {
    /// 一个框在看得清的缩放下能放几样东西：组比它大就拆。
    pub frame: usize,
    /// 旧枢纽的成员比它多才拆（拆开后每块仍按 `frame` 分）：只大一点的让它大着，免得天天改。
    pub split_at: usize,
    /// 最上层一屏放得下几样东西：不多于它就不再往上分。
    pub screen: usize,
    /// 少于几样不成枢纽（并进最亲的组，或者散着）。
    pub min_size: usize,
    /// 中心卡要和组里多大比例的其余成员直接相连。
    pub hub_share: f64,
    /// 组至少几样才找中心。
    pub hub_min: usize,
    /// 最上层不少于几个枢纽：再往上分会少于它，这一层就不分。
    pub top_min: usize,
    /// 社区发现的起始分辨率。
    pub resolution: f64,
}

/// 已有的枢纽：主题卡（id 是它自己）或者连接多的卡（id 是那张卡，`members` 不含它自己）。
/// `members` 是直接下属：卡或别的枢纽的 id。
pub struct Seed {
    pub id: Id,
    pub members: Vec<Id>,
    /// 用户确认过的：成员不动。
    pub fixed: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Member {
    Card(Id),
    /// 输出里另一个枢纽的下标。
    Pivot(usize),
}

#[derive(Clone, Debug)]
pub struct Pivot {
    /// 认回的旧枢纽；None 是新长出来的。
    pub old: Option<Id>,
    /// 第几轮分出来的（0 是直接在卡上分的）。
    pub level: usize,
    pub parent: Option<usize>,
    pub members: Vec<Member>,
    /// 中心卡：有就是这张卡自己当枢纽，没有就是主题枢纽（AI 起名）。
    pub centre: Option<Id>,
    /// 从这个旧枢纽拆出来的（留旧 id 的那块也有）；没拆就是 None。
    pub split_from: Option<Id>,
}

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Card(Id),
    Pivot(usize),
}

/// 卡、边（无向，同一对可重复，权重相加）、旧枢纽进，枢纽出（下层在前，`parent` 指向上层）。
pub fn pivots(cards: &[Id], edges: &[(Id, Id, f64)], seeds: &[Seed], r: &PivotRules) -> Vec<Pivot> {
    let mut ids = cards.to_vec();
    ids.sort();
    ids.dedup();
    let at: HashMap<Id, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let mut adj: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); ids.len()];
    for (a, b, w) in edges {
        if let (Some(&a), Some(&b)) = (at.get(a), at.get(b)) {
            if a != b {
                *adj[a].entry(b).or_default() += w;
                *adj[b].entry(a).or_default() += w;
            }
        }
    }
    let mut items: Vec<Item> = ids.iter().map(|id| Item::Card(*id)).collect();
    let mut seeds: Vec<&Seed> = seeds.iter().collect();
    seeds.sort_by_key(|s| s.id);
    let seed_ids: HashSet<Id> = seeds.iter().map(|s| s.id).collect();
    let mut used: HashSet<Id> = HashSet::new();
    let mut out: Vec<Pivot> = Vec::new();
    for level in 0.. {
        // 卡上的第一层总要分（一簇卡就该有个枢纽）；往上再分只在一屏放不下时。
        let crowded = level == 0 || items.len() > r.screen;
        if !crowded && seeds.len() == used.len() {
            break;
        }
        // 这一层每个东西的 id：卡是它自己，枢纽是认回的旧 id。
        let keys: Vec<Option<Id>> = items
            .iter()
            .map(|it| match it {
                Item::Card(id) => Some(*id),
                Item::Pivot(p) => out[*p].old,
            })
            .collect();
        let item_of: HashMap<Id, usize> = keys.iter().enumerate().filter_map(|(i, k)| Some(((*k)?, i))).collect();
        let mut claimed = vec![false; items.len()];
        let mut seeded = Vec::new();
        let before = used.len();
        // 上一层结束时的认领情况。这一层刚认领的下层旧枢纽要到下一层才成为一个东西，
        // 拿边认领边更新的 `used` 判断，上层会在同一层抢先认领、漏掉它。
        let ready = used.clone();
        for s in &seeds {
            // 下属里还有没成形的旧枢纽，就等它先成形（下层先认）。
            if used.contains(&s.id) || s.members.iter().any(|m| seed_ids.contains(m) && *m != s.id && !ready.contains(m)) {
                continue;
            }
            used.insert(s.id);
            let hub = item_of.get(&s.id).copied().filter(|i| matches!(items[*i], Item::Card(_)) && !claimed[*i]);
            let mut mine: Vec<usize> = s.members.iter().filter_map(|m| item_of.get(m).copied()).filter(|i| !claimed[*i]).chain(hub).collect();
            mine.sort();
            mine.dedup();
            if mine.is_empty() {
                continue;
            }
            mine.iter().for_each(|i| claimed[*i] = true);
            seeded.push(Group { items: mine, old: Some(s.id), centre: hub, fixed: s.fixed, split_from: None });
        }
        // 还在等的旧枢纽：成员和它自己（中心卡）都留给它认领，不参加新分组，原样往上走。
        let reserved: HashSet<Id> = seeds.iter().filter(|s| !used.contains(&s.id)).flat_map(|s| s.members.iter().copied().chain([s.id])).collect();
        let free: Vec<usize> = (0..items.len()).filter(|i| !claimed[*i] && !keys[*i].is_some_and(|k| reserved.contains(&k))).collect();
        let card = |i: usize| matches!(items[i], Item::Card(_));
        let groups = step(&adj, seeded, &free, crowded, &card, r);
        // 收不动就停：没有旧枢纽认领、也没有一组多于一样东西，上一层不会比这一层少，再分只会原地打转。
        if used.len() == before && groups.iter().all(|g| g.items.len() <= 1) {
            break;
        }
        // 往上的层：分出来不到 top_min 组就不分（别把整个最上层并成一个）；旧枢纽认领的层不在此限。
        if level > 0 && used.len() == before && groups.len() < r.top_min {
            break;
        }
        // 每组成为上一层的一个东西；没进组的原样上去。
        let mut next: Vec<Item> = Vec::new();
        let mut to = vec![usize::MAX; items.len()];
        for g in &groups {
            let p = out.len();
            let members = g.items.iter().map(|i| match items[*i] {
                Item::Card(id) => Member::Card(id),
                Item::Pivot(q) => Member::Pivot(q),
            });
            let members: Vec<Member> = members.collect();
            for m in &members {
                if let Member::Pivot(q) = m {
                    out[*q].parent = Some(p);
                }
            }
            let centre = g.centre.and_then(|c| keys[c]);
            out.push(Pivot { old: g.old, level, parent: None, members, centre, split_from: g.split_from });
            g.items.iter().for_each(|i| to[*i] = next.len());
            next.push(Item::Pivot(p));
        }
        for (i, it) in items.iter().enumerate() {
            if to[i] == usize::MAX {
                to[i] = next.len();
                next.push(*it);
            }
        }
        let mut up: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); next.len()];
        for (i, row) in adj.iter().enumerate() {
            for (j, w) in row {
                if to[i] != to[*j] {
                    *up[to[i]].entry(to[*j]).or_default() += w;
                }
            }
        }
        (items, adj) = (next, up);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules() -> PivotRules {
        PivotRules { frame: 6, split_at: 6, screen: 2, min_size: 3, hub_share: 0.5, hub_min: 4, top_min: 1, resolution: 1.0 }
    }

    /// 每簇 5 张卡两两相连，簇和簇之间一条细边。
    fn cliques(n: usize, from: u128) -> (Vec<Id>, Vec<(Id, Id, f64)>) {
        let mut cards = vec![];
        let mut edges = vec![];
        for c in 0..n as u128 {
            let base = from + c * 10;
            for i in 0..5 {
                cards.push(Id(base + i));
                for j in i + 1..5 {
                    edges.push((Id(base + i), Id(base + j), 1.0));
                }
            }
            if c > 0 {
                edges.push((Id(base), Id(base - 10), 0.1));
            }
        }
        (cards, edges)
    }

    /// 稳定：把第一次的结果当旧枢纽，再加几张连到旧簇的新卡和一个新簇，旧枢纽的成员一张不少、
    /// 也没被别的组抢走；新卡并进它连着的旧枢纽，新簇自成新枢纽。
    #[test]
    fn adding_cards_keeps_old_pivots() {
        let (mut cards, mut edges) = cliques(4, 0);
        let first = pivots(&cards, &edges, &[], &rules());
        let seeds: Vec<Seed> = first
            .iter()
            .enumerate()
            .map(|(k, p)| Seed {
                id: Id(1000 + k as u128),
                members: p.members.iter().map(|m| match m { Member::Card(c) => *c, Member::Pivot(q) => Id(1000 + *q as u128) }).collect(),
                fixed: false,
            })
            .collect();
        cards.push(Id(500));
        edges.push((Id(500), Id(0), 1.0));
        edges.push((Id(500), Id(1), 1.0));
        let (more, more_edges) = cliques(1, 600);
        cards.extend(more);
        edges.extend(more_edges);
        let second = pivots(&cards, &edges, &seeds, &rules());
        for (k, p) in first.iter().enumerate() {
            let again = second.iter().find(|q| q.old == Some(Id(1000 + k as u128))).expect("旧枢纽认回来了");
            let cards_of = |p: &Pivot| p.members.iter().filter_map(|m| if let Member::Card(c) = m { Some(*c) } else { None }).collect::<HashSet<_>>();
            assert!(cards_of(&again).is_superset(&cards_of(p)));
        }
        let home = second.iter().find(|p| p.members.contains(&Member::Card(Id(500)))).unwrap();
        assert!(home.members.contains(&Member::Card(Id(0))));
        assert!(second.iter().any(|p| p.old.is_none() && p.members.contains(&Member::Card(Id(600)))));
    }

    /// 嵌套的旧枢纽：下层三个先认回，上层要等它们成了上一层的东西再认，认回时成员就是这三个。
    #[test]
    fn nested_seeds_are_claimed_level_by_level() {
        let (cards, edges) = cliques(3, 0);
        let low = |id: u128, base: u128| Seed { id: Id(id), members: (base..base + 5).map(Id).collect(), fixed: false };
        let seeds = [low(1000, 0), low(1001, 10), low(1002, 20), Seed { id: Id(2000), members: vec![Id(1000), Id(1001), Id(1002)], fixed: false }];
        let got = pivots(&cards, &edges, &seeds, &rules());
        let top = got.iter().find(|p| p.old == Some(Id(2000))).expect("上层旧枢纽认回来了");
        let olds: HashSet<Option<Id>> = top.members.iter().map(|m| match m { Member::Pivot(q) => got[*q].old, Member::Card(_) => None }).collect();
        assert_eq!(olds, HashSet::from([Some(Id(1000)), Some(Id(1001)), Some(Id(1002))]));
    }

    /// 中心规则：一张卡连着组里所有别的卡（别的卡之间只零星相连）就当中心；五张卡两两相连时没有唯一的中心。
    #[test]
    fn hub_card_becomes_centre() {
        let hub = Id(1);
        let cards: Vec<Id> = (1..=6).map(Id).collect();
        let mut edges: Vec<(Id, Id, f64)> = (2..=6).map(|i| (hub, Id(i), 1.0)).collect();
        edges.push((Id(2), Id(3), 1.0));
        let got = pivots(&cards, &edges, &[], &rules());
        assert_eq!(got[0].centre, Some(hub));
        let (c, e) = cliques(1, 0);
        assert_eq!(pivots(&c, &e, &[], &rules())[0].centre, None);
    }

    /// 最上层不少于 top_min：四簇再往上分只会并成一两个，这层就不分，停在四个。
    #[test]
    fn top_level_keeps_min_count() {
        let (c, e) = cliques(4, 0);
        let r = PivotRules { top_min: 3, ..rules() };
        let got = pivots(&c, &e, &[], &r);
        assert!(got.iter().all(|p| p.level == 0) && got.len() == 4);
    }

    /// 小组里"一张卡连着大多数"不算中心：组不到 hub_min 样就没有中心。
    #[test]
    fn small_group_has_no_centre() {
        let cards: Vec<Id> = (1..=4).map(Id).collect();
        let edges: Vec<(Id, Id, f64)> = (2..=4).map(|i| (Id(1), Id(i), 1.0)).collect();
        let r = PivotRules { hub_min: 5, ..rules() };
        assert_eq!(pivots(&cards, &edges, &[], &r)[0].centre, None);
    }
}
