//! 近邻检索的接口。现在是暴力余弦（flat.rs，一万节点以内够用）；以后换 HNSW 只加一个实现。

use std::collections::HashMap;

use kb_domain::Id;

pub trait Nearest: Send + Sync {
    /// 写入或替换一个块的向量。
    fn put(&mut self, id: Id, block: u32, vec: Vec<f32>);
    fn remove(&mut self, id: Id, block: u32);
    /// 最近的 k 个块：(节点, 块, 相似度)，从近到远。向量都已归一，相似度 = 点积。
    fn top(&self, query: &[f32], k: usize) -> Vec<(Id, u32, f32)>;
    /// 一个节点已算好的全部块向量（逐段查近邻的查询）。
    fn vectors_of(&self, id: Id) -> Vec<Vec<f32>>;
}

/// 多个查询向量 → 每个节点只留最像的一对 → 按相似度排前 k，从近到远；`exclude` 是查询自己的节点。
/// `similar` 用卡自己的块向量当查询；隐藏联系的概念比对、正文比对也走这里，不写第二份。
/// shortcut: 每个查询只取前 3k 块，某节点最好的一块排在 3k 之外会漏，一万节点内可接受。
pub fn nearest(index: &dyn Nearest, queries: &[Vec<f32>], k: usize, exclude: Id) -> Vec<(Id, f32)> {
    let mut best: HashMap<Id, f32> = HashMap::new();
    for q in queries {
        for (id, _, s) in index.top(q, k * 3) {
            if id != exclude {
                let e = best.entry(id).or_insert(s);
                *e = e.max(s);
            }
        }
    }
    let mut out: Vec<_> = best.into_iter().collect();
    out.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out.truncate(k);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flat::Flat;

    #[test]
    fn each_node_keeps_best_pair_and_query_node_is_excluded() {
        let mut f = Flat::default();
        f.put(Id(1), 0, vec![1.0, 0.0]);
        f.put(Id(1), 1, vec![0.0, 1.0]);
        f.put(Id(2), 0, vec![0.8, 0.6]);
        f.put(Id(2), 1, vec![0.0, 1.0]);
        f.put(Id(3), 0, vec![0.6, 0.8]);
        let q = f.vectors_of(Id(1));
        let r = nearest(&f, &q, 5, Id(1));
        // 节点 2 两块都有命中，只留最好的一对（块 1 与查询块 1 点积 1.0）；节点 1 自己不出现。
        assert_eq!(r.iter().map(|x| x.0).collect::<Vec<_>>(), vec![Id(2), Id(3)]);
        assert!((r[0].1 - 1.0).abs() < 1e-6);
    }
}
