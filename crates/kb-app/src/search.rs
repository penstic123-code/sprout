//! 搜索框的状态（roadmap P6 包 ④）：打的字、发出去的那次、回来的结果。
//! 搜索走命令线程上的 `search` 命令（混合检索），界面不等：同一时间只有一次在路上，回来后字又变了再发下一次。

use kb_domain::Id;

#[derive(Default)]
pub struct Search {
    pub query: String,
    /// 在路上的那次查询。
    waiting: Option<String>,
    /// 结果对应的查询，和结果（节点 id、标题）。
    shown: String,
    pub hits: Vec<(Id, String)>,
    /// 下一帧把键盘焦点给搜索框（Ctrl+F）。
    pub grab: bool,
}

impl Search {
    /// 这一帧该发的查询：字变了、没有在路上的。清空了就直接清掉结果。
    pub fn due(&mut self) -> Option<String> {
        let q = self.query.trim().to_string();
        if q.is_empty() {
            self.hits.clear();
            self.shown.clear();
            return None;
        }
        if self.waiting.is_some() || q == self.shown {
            return None;
        }
        self.waiting = Some(q.clone());
        Some(q)
    }

    pub fn found(&mut self, query: String, hits: Vec<(Id, String)>) {
        self.waiting = None;
        self.shown = query;
        self.hits = hits;
    }

    /// 选了一条：收起结果。
    pub fn close(&mut self) {
        self.query.clear();
        self.hits.clear();
        self.shown.clear();
    }
}
