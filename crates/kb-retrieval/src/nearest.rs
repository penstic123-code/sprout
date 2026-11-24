//! 近邻检索的接口。现在是暴力余弦（flat.rs，一万节点以内够用）；以后换 HNSW 只加一个实现。

use kb_domain::Id;

pub trait Nearest: Send + Sync {
    /// 写入或替换一个块的向量。
    fn put(&mut self, id: Id, block: u32, vec: Vec<f32>);
    fn remove(&mut self, id: Id, block: u32);
    /// 最近的 k 个块：(节点, 块, 相似度)，从近到远。向量都已归一，相似度 = 点积。
    fn top(&self, query: &[f32], k: usize) -> Vec<(Id, u32, f32)>;
}
