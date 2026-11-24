//! RRF（倒数排名融合）：每个榜单里排第 r 的得 1/(k + r)，各榜相加。不用比较不同榜单的分数。

use std::collections::HashMap;

use kb_domain::Id;

/// 分数相同按先出现的排前面，所以结果是确定的。
pub fn rrf(lists: &[Vec<Id>], k: f32) -> Vec<Id> {
    let mut score: HashMap<Id, (f32, usize)> = HashMap::new();
    let mut seen = 0;
    for list in lists {
        for (rank, &id) in list.iter().enumerate() {
            let e = score.entry(id).or_insert_with(|| {
                seen += 1;
                (0.0, seen)
            });
            e.0 += 1.0 / (k + rank as f32 + 1.0);
        }
    }
    let mut out: Vec<_> = score.into_iter().collect();
    out.sort_by(|a, b| b.1.0.total_cmp(&a.1.0).then(a.1.1.cmp(&b.1.1)));
    out.into_iter().map(|(id, _)| id).collect()
}
