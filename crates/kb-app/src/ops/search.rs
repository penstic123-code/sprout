//! 搜索：找笔记和找对话（聊天的读写在 ai.rs，这里只放搜索的命令调用）。

use serde_json::json;

use super::Worker;

impl Worker {
    pub(super) fn search(&self, query: &str) -> Vec<crate::search::Hit> {
        crate::search::hits(&self.run("search", json!({ "query": query })).unwrap_or_default())
    }

    /// 搜对话（search_chat 命令），摘要折成一行。
    pub(super) fn search_chats(&self, query: &str) -> Vec<crate::search::ChatHit> {
        let out = self.run("search_chat", json!({ "query": query })).unwrap_or_default();
        let hits = out["hits"].as_array().cloned().unwrap_or_default();
        let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        hits.iter()
            .filter_map(|h| Some(crate::search::ChatHit { id: h["session"].as_str()?.parse().ok()?, title: h["title"].as_str()?.to_string(), snippet: one_line(h["snippet"].as_str().unwrap_or("")) }))
            .collect()
    }
}
