//! 新集群和旧主题对上号（design/organize.md 涌现主题）：按重叠（Jaccard）匹配，名字和 id 尽量不变。
//! 迟滞：重叠不低于 `keep` 就算同一个主题；只有重叠掉到 `rewrite` 以下才改它的成员。
//! 所以成员小幅进出不会让主题天天改动，也不会在两个阈值之间反复拆合。
//! 用户锁定的主题不传进来（调用方在聚类前就把它们的成员拿掉了），这里只管 AI 自己的草稿主题。

use std::collections::BTreeSet;

use kb_domain::Id;

#[derive(Clone, Debug)]
pub struct TopicRules {
    /// 少于几张卡的集群不成主题。
    pub min_size: usize,
    /// 重叠不低于它就是同一个主题（保住名字和 id）。
    pub keep: f64,
    /// 同一个主题，重叠低于它才改成员。
    pub rewrite: f64,
}

/// 已有的（草稿）主题和它现在的成员。
pub struct Existing {
    pub id: Id,
    pub members: Vec<Id>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Proposal {
    /// 新主题，等 AI 命名。
    New { members: Vec<Id> },
    /// 旧主题成员变化太大，改成这些成员（名字可由 AI 重写）。
    Update { topic: Id, members: Vec<Id> },
}

/// 两个成员集合的重叠（交 / 并）；"算不算同一个主题"的度量只有这一份。
pub fn jaccard(a: &BTreeSet<Id>, b: &BTreeSet<Id>) -> f64 {
    let inter = a.intersection(b).count() as f64;
    let union = (a.len() + b.len()) as f64 - inter;
    if union == 0.0 { 0.0 } else { inter / union }
}

/// 每个旧主题最多认领一个集群，重叠大的先认领；输出按集群顺序。
pub fn match_topics(clusters: &[Vec<Id>], existing: &[Existing], rules: &TopicRules) -> Vec<Proposal> {
    let big: Vec<BTreeSet<Id>> = clusters.iter().filter(|c| c.len() >= rules.min_size).map(|c| c.iter().copied().collect()).collect();
    let olds: Vec<BTreeSet<Id>> = existing.iter().map(|e| e.members.iter().copied().collect()).collect();
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (ci, c) in big.iter().enumerate() {
        for (ei, e) in olds.iter().enumerate() {
            let j = jaccard(c, e);
            if j >= rules.keep {
                pairs.push((j, ci, ei));
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let (mut owner, mut taken) = (vec![None; big.len()], vec![false; existing.len()]);
    for (j, ci, ei) in pairs {
        if owner[ci].is_none() && !taken[ei] {
            owner[ci] = Some((ei, j));
            taken[ei] = true;
        }
    }
    big.iter()
        .zip(owner)
        .filter_map(|(c, o)| {
            let members: Vec<Id> = c.iter().copied().collect();
            match o {
                None => Some(Proposal::New { members }),
                Some((ei, j)) if j < rules.rewrite => Some(Proposal::Update { topic: existing[ei].id, members }),
                Some(_) => None,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hysteresis_keeps_small_drift() {
        let r = TopicRules { min_size: 3, keep: 0.3, rewrite: 0.7 };
        let ids = |v: &[u128]| v.iter().map(|n| Id(*n)).collect::<Vec<_>>();
        let old = [Existing { id: Id(100), members: ids(&[1, 2, 3, 4]) }];
        // 进了一张：重叠 0.8，不动。
        assert!(match_topics(&[ids(&[1, 2, 3, 4, 5])], &old, &r).is_empty());
        // 变化大：重叠 0.4，同一个主题改成员。
        assert_eq!(match_topics(&[ids(&[1, 2, 6, 7])], &old, &r), vec![Proposal::Update { topic: Id(100), members: ids(&[1, 2, 6, 7]) }]);
        // 几乎不重叠：新主题；太小的不算。
        assert_eq!(match_topics(&[ids(&[8, 9, 10]), ids(&[11, 12])], &old, &r), vec![Proposal::New { members: ids(&[8, 9, 10]) }]);
    }
}
