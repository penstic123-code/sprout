//! 检索的接口（design/retrieval.md）：命令层只认 `Hit` 和 `SearchMode`，
//! 向量检索由 kb-retrieval 实现 `Retriever`，向量表由 kb-store 实现 `VectorStore`，两边互不依赖。

use std::{collections::HashMap, sync::Arc};

use serde::Deserialize;

use crate::{extract::FilePage, Id, Node, Store, StoreError};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    /// 全文 + 向量，向量没准备好时自动只用全文。
    #[default]
    Hybrid,
    Text,
}

/// 一条命中：来源 id 和命中的片段。`related` = 不是搜到的，是沿关系扩展来的邻居。
#[derive(Clone, PartialEq, Debug)]
pub struct Hit {
    pub id: Id,
    pub snippet: String,
    pub related: bool,
    /// 命中在附件文字里时是哪个文件的哪一页；命中卡自己的正文是 None。
    pub page: Option<FilePage>,
}

pub trait Retriever: Send + Sync {
    fn retrieve(&self, query: &str, limit: usize, mode: SearchMode) -> Result<Vec<Hit>, StoreError>;
    /// 和某张卡向量最近的卡（不含它自己）与余弦相似度，从近到远（design/organize.md 去重的候选）。
    /// 向量没准备好时为空。
    fn similar(&self, id: Id, k: usize) -> Result<Vec<(Id, f32)>, StoreError>;
    /// 给表里还没有向量的概念算本地向量并写回（隐藏联系，design/organize.md）；模型没准备好时什么也不做。
    fn embed_concepts(&self) -> Result<(), StoreError> {
        Ok(())
    }
    /// 隐藏联系的候选卡对（design/organize.md「找卡对」）：从 `sources` 出发，概念近、正文远、跨区域、还没有关系的卡。
    /// 概念向量或模型没准备好时为空。
    fn hidden_pairs(&self, _sources: &[Id], _q: &HiddenQuery) -> Result<Vec<HiddenPair>, StoreError> {
        Ok(Vec::new())
    }
}

/// 找隐藏联系卡对的三个数（设置 `[organize.hidden]`）。
#[derive(Clone, Copy, Debug)]
pub struct HiddenQuery {
    /// 概念相似度不低于它。
    pub concept_min: f32,
    /// 正文相似度不高于它。
    pub body_max: f32,
    /// 每张出发卡最多留几对。
    pub per_card: usize,
}

/// 一对候选：从 `from` 指向 `to`，已按"概念相似度 − 正文相似度"排好。带两张卡的概念文字只为让整理的判断请求看，不写进任何地方。
#[derive(Clone, Debug)]
pub struct HiddenPair {
    pub from: Id,
    pub to: Id,
    pub from_concepts: Vec<String>,
    pub to_concepts: Vec<String>,
}

/// 只用全文的检索：没有装向量检索时 `Store::retrieve` 的默认做法。
/// 片段取正文开头，长度的取舍在 `SNIPPET_CHARS`。
pub fn text_hits<S: Store + ?Sized>(store: &S, query: &str, limit: usize) -> Result<Vec<Hit>, StoreError> {
    let snap = store.snapshot();
    let ids = store.search(query, limit)?;
    Ok(ids
        .into_iter()
        .filter_map(|id| snap.nodes.get(&id))
        .map(|n| {
            let (snippet, page) = attached_snippet(store, n, query, SNIPPET_CHARS).unzip();
            Hit { id: n.id, snippet: snippet.unwrap_or_else(|| n.body.chars().take(SNIPPET_CHARS).collect()), related: false, page: page.flatten() }
        })
        .collect())
}

const SNIPPET_CHARS: usize = 120;

/// 正文里没有问句原文、命中多半在附件文字里时，取附件命中的那一页：(片段, 文件和页)。正文里有就是 None（片段取正文）。
pub fn attached_snippet<S: Store + ?Sized>(store: &S, n: &Node, query: &str, chars: usize) -> Option<(String, Option<FilePage>)> {
    if n.body.contains(query) {
        return None;
    }
    let (at, text) = store.attachment_hit(n.id, query).ok()??;
    Some((text.chars().take(chars).collect(), Some(at)))
}

/// 一个块的向量：(节点, 块序号) 一行。`hash` 是块文本的内容哈希。
#[derive(Clone, Debug)]
pub struct BlockVec {
    pub id: Id,
    pub block: u32,
    pub hash: String,
    pub vec: Vec<f32>,
}

/// 隐藏联系的一条概念（表 `concept` 的一行）：一句短话，说这张卡背后的道理。对人隐形，只有整理读它。
#[derive(Clone, Debug)]
pub struct Concept {
    pub node: Id,
    pub slot: u8,
    pub text: String,
    /// 写它时这张卡"标题 + 正文"的 `fnv64`；和现在的不同就是该重写了。
    pub hash: u64,
    /// 本地向量；还没算（或换过向量模型）是 None。
    pub vec: Option<Vec<f32>>,
}

/// 向量表 `embedding`（派生表，随时可以清空重建）。
pub trait VectorStore: Store {
    /// 某个模型已算好的块：(节点, 块序号) -> 内容哈希。
    fn embedded(&self, model: &str) -> Result<HashMap<(Id, u32), String>, StoreError>;
    /// 某个模型的全部向量，启动时读进内存。
    fn all_vectors(&self, model: &str) -> Result<Vec<BlockVec>, StoreError>;
    /// 一次写入：先删掉别的模型的旧行（换模型 = 整表重建），再删 `remove`，再写 `put`。
    fn put_vectors(&self, model: &str, put: Vec<BlockVec>, remove: Vec<(Id, u32)>) -> Result<(), StoreError>;
    /// 全部概念；`vec` 只在算它的模型是 `model` 时给。
    fn concepts(&self, model: &str) -> Result<Vec<Concept>, StoreError>;
    /// 还没有 `model` 向量的概念（`vec` 都是 None）；算向量只读这些，不把整张表读出来。
    fn concepts_unembedded(&self, model: &str) -> Result<Vec<Concept>, StoreError>;
    /// 给概念写向量（模型 `model`）：别的模型算的向量先清掉，文字留着。
    fn put_concept_vecs(&self, model: &str, put: Vec<(Id, u8, Vec<f32>)>) -> Result<(), StoreError>;
    /// 每次快照更新后调用 `f`（在写入线程上，要快）。块变没变由订阅者按哈希自己比。
    fn on_change(&self, f: Box<dyn Fn() + Send>);
    /// 装上向量检索，之后 `Store::retrieve` 走它。只装一次；由 `kb_retrieval::attach` 调用。
    /// 检索那边只弱引用存储，所以这里持有它不会成环。
    fn set_retriever(&self, r: Arc<dyn Retriever>);
}
