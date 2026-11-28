//! 搜索浮层的状态（roadmap P6 包 ④、S4）：开没开、打的字、发出去的那次、回来的结果、当前选中第几条。
//! 搜索走命令线程上的 `search` 命令（混合检索），界面不等：同一时间只有一次在路上，回来后字又变了再发下一次。

use std::ops::Range;

use kb_domain::{Id, Snapshot};
use kb_theme::Theme;

/// 一条结果：卡的 id、标题和命中处的摘要（一行）。
pub struct Hit {
    pub id: Id,
    pub title: String,
    pub snippet: String,
    /// 卡的种类（行首图标）；摆在哪块白板（右边小签，没摆的 None）。
    pub kind: String,
    pub region: Option<String>,
    pub region_id: Option<Id>,
    /// 区域色签的颜色：结果回来时按 `Theme::region_solid` 算一次（`Search::found`），画的时候直接用。
    pub tag_color: Option<[f32; 4]>,
}

/// 一个搜到的对话：id、标题、命中处的摘要。
pub struct ChatHit {
    pub id: Id,
    pub title: String,
    pub snippet: String,
}

#[derive(Default)]
pub struct Search {
    pub open: bool,
    /// 刚打开的那一帧抢一次焦点（只抢一次，避免每帧 request_focus 反复打断 Windows 输入法）。
    pub fresh: bool,
    pub query: String,
    /// 在路上的那次查询。
    waiting: Option<String>,
    /// 结果对应的查询，和结果。
    shown: String,
    pub hits: Vec<Hit>,
    /// "会话"组（search_chat），排在卡片后面；上下键、当前条把两组当一列。
    pub chats: Vec<ChatHit>,
    /// 当前条（上下键）。
    pub sel: usize,
    /// 选定要跳去的卡（回车或点了一条）；intents.rs 取走去跳。
    pub picked: Option<Id>,
    /// 选定要打开的对话；intents.rs 取走，交给聊天栏。
    pub picked_chat: Option<Id>,
    /// 在闪卡页打开搜索时只搜闪卡，不搜普通笔记和对话。
    pub flashcards_only: bool,
    /// 从卡片背面点「添加连接」打开搜索时记录源卡：只搜可连接的卡片（排除自身与会话），选中即连线。
    pub connect_from: Option<Id>,
}

impl Search {
    pub fn show(&mut self, flashcards_only: bool) {
        self.open = true;
        self.fresh = true;
        self.flashcards_only = flashcards_only;
        self.connect_from = None;
    }

    /// 从卡片背面点「添加连接」叫出搜索，选定卡片后与 `from` 建立连接。
    pub fn show_connect(&mut self, from: Id) {
        *self = Self { open: true, fresh: true, connect_from: Some(from), ..Self::default() };
    }

    /// 这一帧该发的查询：字变了、没有在路上的。清空了就直接清掉结果。
    pub fn due(&mut self) -> Option<String> {
        let q = self.query.trim().to_string();
        if q.is_empty() {
            self.hits.clear();
            self.shown.clear();
            self.chats.clear();
            return None;
        }
        if self.waiting.is_some() || q == self.shown {
            return None;
        }
        self.waiting = Some(q.clone());
        Some(q)
    }

    pub fn found(&mut self, query: String, mut hits: Vec<Hit>, mut chats: Vec<ChatHit>, snap: &Snapshot, theme: &Theme) {
        if self.flashcards_only {
            hits.retain(|h| snap.nodes.get(&h.id).is_some_and(|n| kb_domain::deck::mark(snap, n).is_some()));
            chats.clear();
        }
        if let Some(from) = self.connect_from {
            hits.retain(|h| h.id != from);
            chats.clear();
        }
        for h in &mut hits {
            h.tag_color = h.region_id.and_then(|r| theme.region_solid(snap.regions.get(&r)?.style.as_deref())).map(|c| c.0);
        }
        self.waiting = None;
        self.shown = query;
        self.hits = hits;
        self.chats = chats;
        self.sel = 0;
    }

    /// 上下键：在前 n 条里循环（n 是屏上放得下的条数）。
    pub fn step(&mut self, n: usize, down: bool) {
        if n > 0 {
            self.sel = if down { (self.sel + 1) % n } else { (self.sel + n - 1) % n };
        }
    }

    /// 收起：字和结果都清掉。
    pub fn close(&mut self) {
        *self = Self::default();
    }
}

/// text 里命中查询词（按空白分词、不分大小写）的字节范围，已合并、从左到右。
pub fn marks(text: &str, query: &str) -> Vec<Range<usize>> {
    let (low, mut out): (String, Vec<Range<usize>>) = (text.to_lowercase(), Vec::new());
    // 转小写改了字节数（个别外文字母）就不标，免得范围落在字符中间。
    if low.len() != text.len() {
        return out;
    }
    for w in query.to_lowercase().split_whitespace() {
        out.extend(low.match_indices(w).map(|(i, m)| i..i + m.len()));
    }
    out.sort_by_key(|r| r.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for r in out {
        match merged.last_mut() {
            Some(l) if r.start <= l.end => l.end = l.end.max(r.end),
            _ => merged.push(r),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::marks;

    #[test]
    fn marks_merge_and_ignore_case() {
        assert_eq!(marks("Rust 与 rust 语言", "RUST 语言"), vec![0..4, 9..13, 14..20]);
        assert_eq!(marks("ab", "abc"), Vec::<std::ops::Range<usize>>::new());
        assert_eq!(marks("abcd", "ab bc"), vec![0..3]);
    }
}
