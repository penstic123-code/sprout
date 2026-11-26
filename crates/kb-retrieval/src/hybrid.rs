//! 混合检索：全文和向量各取 top-k，RRF 合并，沿关系扩展一层，按 token 预算截断。

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, OnceLock, RwLock, Weak},
};

use kb_domain::{extract::FilePage, HiddenPair, HiddenQuery, Hit, Id, Node, Retriever, SearchMode, Snapshot, Status, StoreError, VectorStore};

use crate::{blocks, concepts, embedder::Embedder, fusion::rrf, nearest::{nearest, Nearest}, settings::Settings, sync, tokens};

pub struct Retrieval {
    /// 弱引用：存储持有检索（`set_retriever`），检索反过来只借用存储，不成环，知识库关掉时能正常释放。
    pub(crate) store: Weak<dyn VectorStore>,
    pub(crate) settings: Settings,
    /// 模型准备好（下载、加载完）才有；之前检索只用全文。
    pub(crate) embedder: OnceLock<Arc<dyn Embedder>>,
    pub(crate) index: RwLock<Box<dyn Nearest>>,
    /// 每张卡引用的附件切好的块（后台线程只重切附件文字变了的卡）：算向量、挑片段都用它。
    pub(crate) files: RwLock<sync::Files>,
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
            .filter_map(|id| snap.nodes.get(id))
            .filter(|n| findable(n))
            // 先滤后截：被合并的卡占了名额再被滤掉，结果会少于 limit。
            .take(limit)
            .map(|n| {
                let (snippet, page) = self.snippet(&*store, n, query, best.get(&n.id).copied());
                Hit { id: n.id, snippet, related: false, page }
            })
            .collect();
        hits.extend(self.neighbors(&*store, &snap, &hits));
        Ok(self.within_budget(hits))
    }

    /// 这张卡的每一块向量（索引里已算好的）各去查近邻，每张别的卡只留最像的一对，合起来排前 k（`nearest`）。
    /// 卡刚建、后台还没把它的块算进索引时，当场给它的块算向量（和旧做法一样在调用方线程上）；模型没准备好就是空。
    fn similar(&self, id: Id, k: usize) -> Result<Vec<(Id, f32)>, StoreError> {
        let mut queries = self.index.read().expect("索引锁坏了").vectors_of(id);
        if let (true, Some(e), Some(store)) = (queries.is_empty(), self.embedder.get(), self.store.upgrade())
            && let Some(n) = store.snapshot().nodes.get(&id)
        {
            queries = e.embed(&blocks::split(n).into_iter().map(|b| b.text).collect::<Vec<_>>()).map_err(StoreError::Failed)?;
        }
        Ok(nearest(&**self.index.read().expect("索引锁坏了"), &queries, k, id))
    }

    /// 表里没有向量的概念在调用方线程算（整理线程），按检索的批大小分批；只读缺向量的行。模型没准备好就不算，下次再来。
    fn embed_concepts(&self) -> Result<(), StoreError> {
        let (Some(e), Some(store)) = (self.embedder.get(), self.store.upgrade()) else { return Ok(()) };
        for batch in store.concepts_unembedded(e.model())?.chunks(self.settings.batch.max(1)) {
            let vecs = e.embed(&batch.iter().map(|c| c.text.clone()).collect::<Vec<_>>()).map_err(StoreError::Failed)?;
            store.put_concept_vecs(e.model(), batch.iter().zip(vecs).map(|(c, v)| (c.node, c.slot, v)).collect())?;
        }
        Ok(())
    }

    /// 概念索引每次现建（一天调一次，几百行）；找法在 concepts.rs。
    fn hidden_pairs(&self, sources: &[Id], q: &HiddenQuery) -> Result<Vec<HiddenPair>, StoreError> {
        let (Some(e), Some(store)) = (self.embedder.get(), self.store.upgrade()) else { return Ok(Vec::new()) };
        let concepts = store.concepts(e.model())?;
        // 每取一张卡的向量才拿一下读锁：不能整段占着，否则后台写锁排队会连带挡住搜索。
        let body_vecs = |id| self.index.read().expect("索引锁坏了").vectors_of(id);
        Ok(concepts::pairs(concepts, &store.snapshot(), &body_vecs, sources, q))
    }
}

/// 被合并的卡不进检索：正文已经并进主卡，白板上也没有它了（design/organize.md 去重）。
/// 被取代的照常出现（白板上还在，淡化），搜索结果带着状态，AI 分得清。
fn findable(n: &Node) -> bool {
    !matches!(n.status, Status::Merged { .. })
}

/// 种子节点沿可走的关系各扩一层，返回新邻居的 id（不含种子），最多 `limit` 个。
fn expand(snap: &Snapshot, seeds: &[Id], limit: usize, min_confidence: f32) -> Vec<Id> {
    let mut seen: HashSet<Id> = seeds.iter().copied().collect();
    let mut out = Vec::new();
    for &id in seeds {
        for r in snap.relations.iter().filter(|r| (r.from == id || r.to == id) && r.trusted(min_confidence)) {
            let other = if r.from == id { r.to } else { r.from };
            if out.len() < limit && snap.nodes.get(&other).is_some_and(findable) && seen.insert(other) {
                out.push(other);
            }
        }
    }
    out
}

impl Retrieval {
    /// 片段和页：向量命中的那一块（附件块存着自己的文件、页和文字）；否则含有问句原文的正文段落；
    /// 否则全文在附件里命中的那一页（正文里没有问句，命中只能在附件）；再否则正文第一段。页只有取自附件文字时才有。
    fn snippet(&self, store: &dyn VectorStore, n: &Node, query: &str, block: Option<u32>) -> (String, Option<FilePage>) {
        let files = self.files.read().expect("附件文字锁坏了");
        let body = blocks::split(n);
        let chars = self.settings.snippet_chars;
        let cut = |b: &blocks::Block| (b.text.chars().take(chars).collect(), b.page.clone());
        if let Some(b) = block.and_then(|k| body.iter().chain(files.get(&n.id).into_iter().flatten()).find(|b| b.key == k)) {
            return cut(b);
        }
        if let Some(b) = body.iter().find(|b| !b.title && b.text.contains(query)) {
            return cut(b);
        }
        if let Some((text, page)) = kb_domain::attached_snippet(store, n, query, chars) {
            return (text, page);
        }
        body.iter().find(|b| !b.title).or(body.first()).map(cut).unwrap_or_default()
    }

    /// 命中节点的直接邻居（两个方向），最多 `related` 个，片段取开头。
    fn neighbors(&self, store: &dyn VectorStore, snap: &Snapshot, hits: &[Hit]) -> Vec<Hit> {
        let s = &self.settings;
        let seeds: Vec<Id> = hits.iter().map(|h| h.id).collect();
        expand(snap, &seeds, s.related, s.suggested_min_confidence)
            .into_iter()
            .filter_map(|id| snap.nodes.get(&id))
            .map(|n| Hit { id: n.id, snippet: self.snippet(store, n, "", None).0, related: true, page: None })
            .collect()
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

#[cfg(test)]
mod tests {
    use kb_domain::{Actor, Relation, RelationKind, RelationStatus, Source, Status};

    use super::*;

    fn node(n: u128) -> Node {
        Node { id: Id(n), kind: "note".into(), status: Status::default(), title: format!("n{n}"), body: String::new(), aliases: vec![] }
    }

    fn rel(to: u128, status: RelationStatus, confidence: f32) -> Relation {
        let source = Some(Source { by: Actor::Ai, model: None, confidence, evidence: String::new(), version: String::new() });
        Relation { from: Id(1), to: Id(to), kind: RelationKind::Semantic("支持".into()), status, source, note: None }
    }

    /// 被拒绝的关系和低把握的提议不进扩展；已确认和高把握的提议进。
    #[test]
    fn expansion_skips_rejected_and_weak_suggestions() {
        let mut snap = Snapshot::default();
        snap.nodes = (1..=5).map(|n| (Id(n), node(n))).collect();
        snap.relations = vec![rel(2, RelationStatus::Rejected, 0.99), rel(3, RelationStatus::Suggested, 0.2), rel(4, RelationStatus::Suggested, 0.9), rel(5, RelationStatus::Confirmed, 0.0)];
        assert_eq!(expand(&snap, &[Id(1)], 10, 0.7), vec![Id(4), Id(5)]);
    }
}
