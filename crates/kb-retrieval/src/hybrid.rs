//! 混合检索：全文和向量各取 top-k，RRF 合并，沿关系扩展一层，按 token 预算截断。

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock, RwLock, Weak},
};

use kb_domain::{Hit, Id, Node, Retriever, SearchMode, Snapshot, StoreError, VectorStore};

use crate::{blocks, embedder::Embedder, fusion::rrf, nearest::Nearest, settings::Settings, tokens};

pub struct Retrieval {
    /// 弱引用：存储持有检索（`set_retriever`），检索反过来只借用存储，不成环，知识库关掉时能正常释放。
    pub(crate) store: Weak<dyn VectorStore>,
    pub(crate) settings: Settings,
    /// 模型准备好（下载、加载完）才有；之前检索只用全文。
    pub(crate) embedder: OnceLock<Arc<dyn Embedder>>,
    pub(crate) index: RwLock<Box<dyn Nearest>>,
}

impl Retriever for Retrieval {
    fn retrieve(&self, query: &str, limit: usize, mode: SearchMode) -> Result<Vec<Hit>, StoreError> {
        let s = &self.settings;
        let store = self.store.upgrade().ok_or_else(|| StoreError::Failed("知识库已关闭".into()))?;
        let snap = store.snapshot();
        let text = store.search(query, s.top_k)?;
        // 向量榜：每个节点只留最近的那一块，块键用来挑片段。
        let mut best: HashMap<Id, u32> = HashMap::new();
        let mut vec_ids = Vec::new();
        if let (SearchMode::Hybrid, Some(e)) = (mode, self.embedder.get()) {
            let q = e.embed_query(query).map_err(StoreError::Failed)?;
            for (id, block, _) in self.index.read().expect("索引锁坏了").top(&q, s.top_k * 3) {
                if best.insert(id, block).is_none() {
                    vec_ids.push(id);
                }
            }
            vec_ids.truncate(s.top_k);
        }
        let fused = rrf(&[text, vec_ids], s.rrf_k);
        let mut hits: Vec<Hit> = fused
            .iter()
            .take(limit)
            .filter_map(|id| snap.nodes.get(id))
            .map(|n| Hit { id: n.id, snippet: self.snippet(n, query, best.get(&n.id).copied()), related: false })
            .collect();
        hits.extend(self.neighbors(&snap, &hits));
        Ok(self.within_budget(hits))
    }

    /// 拿这张卡的标题加第一段当正文算一个向量（不是问句，所以不加问句前缀），在索引里找最近的块，每张卡留最近的一块。
    fn similar(&self, id: Id, k: usize) -> Result<Vec<(Id, f32)>, StoreError> {
        let (Some(store), Some(e)) = (self.store.upgrade(), self.embedder.get()) else { return Ok(Vec::new()) };
        let snap = store.snapshot();
        let Some(n) = snap.nodes.get(&id) else { return Ok(Vec::new()) };
        let text = blocks::split(n).iter().take(2).map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n");
        let q = e.embed(&[text]).map_err(StoreError::Failed)?.remove(0);
        let mut seen = HashSet::from([id]);
        let near = self.index.read().expect("索引锁坏了").top(&q, k * 3);
        Ok(near.into_iter().filter(|(n, _, _)| seen.insert(*n)).map(|(n, _, s)| (n, s)).take(k).collect())
    }
}

impl Retrieval {
    /// 片段：向量命中的那一块；否则含有问句原文的段落；再否则正文第一段。
    fn snippet(&self, n: &Node, query: &str, block: Option<u32>) -> String {
        let bs = blocks::split(n);
        let pick = bs.iter().find(|b| Some(b.key) == block).or_else(|| bs.iter().find(|b| !b.title && b.text.contains(query))).or_else(|| bs.iter().find(|b| !b.title)).or(bs.first());
        pick.map(|b| b.text.chars().take(self.settings.snippet_chars).collect()).unwrap_or_default()
    }

    /// 命中节点的直接邻居（任何关系、两个方向），最多 `related` 个，片段取开头。
    fn neighbors(&self, snap: &Snapshot, hits: &[Hit]) -> Vec<Hit> {
        let have: HashSet<Id> = hits.iter().map(|h| h.id).collect();
        let mut seen = have.clone();
        let mut out = Vec::new();
        for h in hits {
            for r in snap.relations.iter().filter(|r| r.from == h.id || r.to == h.id) {
                let other = if r.from == h.id { r.to } else { r.from };
                if out.len() < self.settings.related && seen.insert(other) {
                    if let Some(n) = snap.nodes.get(&other) {
                        out.push(Hit { id: n.id, snippet: self.snippet(n, "", None), related: true });
                    }
                }
            }
        }
        out
    }

    /// 从前往后累加，超出预算就停；第一条总是留着。
    fn within_budget(&self, hits: Vec<Hit>) -> Vec<Hit> {
        let mut used = 0.0;
        let mut out = Vec::new();
        for h in hits {
            used += tokens::estimate(&h.snippet, &self.settings.tokens);
            if !out.is_empty() && used > self.settings.budget_tokens as f32 {
                break;
            }
            out.push(h);
        }
        out
    }
}
