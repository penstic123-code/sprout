//! 搜索浮层的状态（roadmap P6 包 ④、S4）：开没开、打的字、发出去的那次、回来的结果、当前选中第几条。
//! 搜索走命令线程上的 `search` 命令（混合检索），界面不等：同一时间只有一次在路上，回来后字又变了再发下一次。

use std::{cmp::Reverse, collections::HashSet, ops::Range};

use kb_domain::{Id, Snapshot, deck::Decks, markdown::lead_lines, media};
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

/// `search` 命令的回答 → 浮层里的结果行。命令给的片段是原文（AI 也读它），上屏的这份按卡面同一套取法去掉标题记号和附件链接代码。
pub fn hits(out: &serde_json::Value) -> Vec<Hit> {
    let one_line = |s: &str| {
        let (text, file) = kb_command::card_face(s, usize::MAX);
        let shown = if !text.is_empty() { text } else { file.unwrap_or_default() };
        shown.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    out["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| Some(Hit { id: h["id"].as_str()?.parse().ok()?, title: h["title"].as_str()?.to_string(), snippet: one_line(h["snippet"].as_str().unwrap_or("")), kind: h["kind"].as_str().unwrap_or("note").to_string(), region: h["region"].as_str().map(String::from), region_id: h["region_id"].as_str().and_then(|s| s.parse().ok()), tag_color: None }))
        .collect()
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
    /// "区域"组（design/map.md 第 5 节）：有框实例的枢纽卡（kind = group 等），排在卡片前；上下键统一纳入选择列表。
    pub areas: Vec<Hit>,
    pub hits: Vec<Hit>,
    /// "会话"组（search_chat），排在卡片后面；上下键、当前条把三组当一列。
    pub chats: Vec<ChatHit>,
    /// 当前条（上下键）。
    pub sel: usize,
    /// 选定要飞过去的区域（枢纽卡节点 id）；intents.rs 取走先压返回栈再 fit。
    pub picked_area: Option<Id>,
    /// 选定要跳去的卡（回车或点了一条）；intents.rs 取走去跳。
    pub picked: Option<Id>,
    /// 选定要打开的对话；intents.rs 取走，交给聊天栏。
    pub picked_chat: Option<Id>,
    /// 在闪卡页打开搜索时只搜闪卡，不搜普通笔记和对话。
    pub flashcards_only: bool,
    /// 从卡片背面点「添加连接」打开搜索时记录源卡：只搜可连接的卡片（排除自身与会话），选中即连线。
    pub connect_from: Option<Id>,
    /// 本地元数据匹配缓存键：(查询文本, 快照 rev, 主题版本, 当前地图)；None = 空查询快捷列表。
    local_key: Option<(Option<String>, u64, u64, Option<Id>)>,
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

    /// 这一帧该发的查询：字变了、没有在路上的。从有字清空回到空串时顺手清掉旧搜索结果。
    pub fn due(&mut self) -> Option<String> {
        let q = self.query.trim().to_string();
        if q.is_empty() {
            let had_query = !self.shown.is_empty() || self.waiting.is_some() || self.local_key.as_ref().is_some_and(|(k, ..)| k.is_some());
            if had_query {
                self.areas.clear();
                self.hits.clear();
                self.shown.clear();
                self.waiting = None;
                self.chats.clear();
                self.local_key = None;
                self.sel = 0;
            }
            return None;
        }
        if self.waiting.is_some() || q == self.shown {
            return None;
        }
        self.waiting = Some(q.clone());
        Some(q)
    }

    /// 本地即时同步：空查询填快捷访问（常用白板 + 最近卡片与书籍），有字时先出本地模糊命中（不等后端回来）。
    pub fn sync_local(&mut self, snap: &Snapshot, theme: &Theme, current_map: Option<Id>) -> bool {
        if !self.open || self.flashcards_only {
            return false;
        }
        let q = self.query.trim().to_string();
        if q.is_empty() {
            if self.connect_from.is_some() {
                return false;
            }
            let key = (None, snap.rev, theme.version, current_map);
            if self.local_key.as_ref() == Some(&key) {
                return false;
            }
            self.fill_quick_access(snap, theme, current_map);
            self.local_key = Some(key);
            return true;
        }
        if self.shown == q {
            return false;
        }
        let key = (Some(q.clone()), snap.rev, theme.version, current_map);
        if self.local_key.as_ref() == Some(&key) {
            return false;
        }
        self.search_local(&q, snap, theme, current_map);
        self.local_key = Some(key);
        true
    }

    fn fill_quick_access(&mut self, snap: &Snapshot, theme: &Theme, current_map: Option<Id>) {
        let mut areas: Vec<(bool, Id, Hit)> = Vec::new();
        let mut cards: Vec<(Id, Hit)> = Vec::new();
        for n in snap.nodes.values().filter(|n| n.findable() && !n.status.retired() && n.kind != kb_domain::deck::KIND) {
            if area_frame(snap, n.id).is_some() {
                let on_cur = kb_domain::board::placed(snap, n.id).any(|i| kb_domain::board::map_of(snap, i) == current_map);
                let h = node_hit(snap, theme, current_map, n, body_snippet(&n.body, ""));
                areas.push((on_cur, n.id, h));
            } else if !kb_domain::board::is_board(n) {
                let h = node_hit(snap, theme, current_map, n, body_snippet(&n.body, ""));
                cards.push((n.id, h));
            }
        }
        areas.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        areas.truncate(3);
        cards.sort_by_key(|c| Reverse(c.0));
        cards.truncate(6);
        self.areas = areas.into_iter().map(|(_, _, h)| h).collect();
        self.hits = cards.into_iter().map(|(_, h)| h).collect();
        self.chats.clear();
        self.sel = 0;
    }

    fn search_local(&mut self, query: &str, snap: &Snapshot, theme: &Theme, current_map: Option<Id>) {
        let mut area_scored: Vec<(u32, Id, Hit)> = Vec::new();
        let mut hit_scored: Vec<(u32, Id, Hit)> = Vec::new();
        let split_areas = self.connect_from.is_none();
        for n in snap.nodes.values().filter(|n| n.findable() && !n.status.retired() && n.kind != kb_domain::deck::KIND) {
            if self.connect_from == Some(n.id) {
                continue;
            }
            let Some(score) = node_fuzzy_score(n, query) else { continue };
            let h = node_hit(snap, theme, current_map, n, body_snippet(&n.body, query));
            if split_areas && area_frame(snap, n.id).is_some() {
                area_scored.push((score, n.id, h));
            } else {
                hit_scored.push((score, n.id, h));
            }
        }
        area_scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        area_scored.truncate(6);
        hit_scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        hit_scored.truncate(18);
        self.areas = area_scored.into_iter().map(|(_, _, h)| h).collect();
        self.hits = hit_scored.into_iter().map(|(_, _, h)| h).collect();
        self.sel = 0;
    }

    pub fn found(&mut self, query: String, mut hits: Vec<Hit>, mut chats: Vec<ChatHit>, snap: &Snapshot, theme: &Theme, current_map: Option<Id>) {
        if self.flashcards_only {
            hits.retain(|h| snap.nodes.get(&h.id).is_some_and(|n| kb_domain::deck::mark(snap, n).is_some()));
            chats.clear();
        }
        if let Some(from) = self.connect_from {
            hits.retain(|h| h.id != from);
            chats.clear();
        }
        for h in &mut hits {
            decorate_hit(h, snap, theme, current_map);
        }
        if !query.trim().is_empty() && !self.flashcards_only {
            let mut seen: HashSet<Id> = hits.iter().map(|h| h.id).collect();
            let mut books: Vec<(u32, Id, Hit)> = snap
                .nodes
                .values()
                .filter(|n| is_book(n) && self.connect_from != Some(n.id) && seen.insert(n.id))
                .filter_map(|n| {
                    let score = node_fuzzy_score(n, &query)?;
                    Some((score, n.id, node_hit(snap, theme, current_map, n, body_snippet(&n.body, &query))))
                })
                .collect();
            books.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
            let extra: Vec<Hit> = books.into_iter().map(|(_, _, h)| h).collect();
            // 命中的书排到前面，保证搜书名时一按回车即可进阅读页。
            if !extra.is_empty() {
                let mut merged = extra;
                merged.extend(hits);
                hits = merged;
            }
        }
        let mut areas = Vec::new();
        if !self.flashcards_only && self.connect_from.is_none() {
            let mut cards = Vec::with_capacity(hits.len());
            for h in hits {
                if area_frame(snap, h.id).is_some() {
                    areas.push(h);
                } else {
                    cards.push(h);
                }
            }
            hits = cards;
        }
        self.waiting = None;
        self.shown = query.clone();
        self.local_key = Some((Some(query), snap.rev, theme.version, current_map));
        self.areas = areas;
        self.hits = hits;
        self.chats = chats;
        self.sel = 0;
    }

    /// 闪卡页专用搜索：直接在全库闪卡和卡包名（含子卡包）里做多词 + 子串 + 跳字模糊匹配
    /// （不经过全局前 10 条截断，部分字就能立刻命中）。摘要前面带卡包路径。
    pub fn search_flashcards(&mut self, query: String, snap: &Snapshot, theme: &Theme) {
        let decks = Decks::read(snap);
        let mut scored: Vec<(u32, Hit)> = snap
            .nodes
            .values()
            .filter(|n| !n.status.retired() && kb_domain::deck::mark(snap, n).is_some())
            .filter_map(|n| {
                let score = fuzzy_score(&n.title, &n.body, &query)?;
                let inst = kb_domain::board::placed(snap, n.id).next();
                let region_id = inst.map(|i| i.region);
                let region = region_id.and_then(|r| snap.regions.get(&r)).map(|r| r.name.clone());
                let tag_color = region_id.and_then(|r| crate::region_color::solid(theme, snap, r)).map(|c| c.0);
                let path = decks.home(snap, n.id).map(|d| decks.path(d));
                let snippet = [path.unwrap_or_default(), body_snippet(&n.body, &query)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ");
                Some((score, Hit { id: n.id, title: n.title.clone(), snippet, kind: n.kind.clone(), region, region_id, tag_color }))
            })
            .collect();
        scored.extend(decks.list.iter().filter_map(|k| {
            let score = fuzzy_score(&k.title, "", &query)?;
            // 子卡包写全路径；顶层的名字就是路径，不重复写。
            let snippet = k.parent.map_or_else(String::new, |_| decks.path(k.id));
            Some((score, Hit { id: k.id, title: k.title.clone(), snippet, kind: kb_domain::deck::KIND.into(), region: None, region_id: None, tag_color: None }))
        }));
        scored.sort_by(|(sa, a), (sb, b)| sb.cmp(sa).then_with(|| b.id.cmp(&a.id)));
        scored.truncate(40);
        self.waiting = None;
        self.shown = query;
        self.areas.clear();
        self.hits = scored.into_iter().map(|(_, h)| h).collect();
        self.chats.clear();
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

/// 节点对应的区域框实例（枢纽卡 `is_board` 或有子项的实例），用于搜索「区域」组和点击链接飞到区域。
pub fn area_frame(snap: &Snapshot, node: Id) -> Option<Id> {
    kb_domain::board::placed(snap, node).find(|i| kb_domain::board::is_frame(snap, i)).map(|i| i.id)
}

fn is_book_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".pdf") || lower.ends_with(".epub")
}

/// 这张卡是不是一本书（与 `read_page/data.rs` 同判据：正文链到 `files/*.pdf` 或 `.epub`）。
pub fn is_book(n: &kb_domain::Node) -> bool {
    !n.status.retired()
        && !kb_domain::board::is_board(n)
        && (media::links(&n.body).into_iter().any(|(_, name)| is_book_file(&name))
            || media::attached(&n.body).into_iter().any(|p| is_book_file(&p)))
}

fn excerpt_book(snap: &Snapshot, theme: &Theme, id: Id) -> Option<String> {
    snap.props.get(&id).and_then(|p| kb_domain::Excerpt::of(p))?;
    let kind = kb_domain::RelationKind::Semantic(kb_domain::excerpt::RELATION.into());
    let book = snap.relations.iter().find(|r| r.live() && r.from == id && r.kind == kind)?.to;
    let n = snap.nodes.get(&book).filter(|n| !n.status.retired())?;
    let (title, _) = theme.shown_title(&n.title);
    (!title.is_empty()).then(|| title.to_string())
}

fn join_snippet(book: String, snippet: String) -> String {
    [book, snippet].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ")
}

fn resolve_region(h: &mut Hit, snap: &Snapshot, theme: &Theme, current_map: Option<Id>) {
    h.tag_color = h.region_id.and_then(|r| crate::region_color::solid(theme, snap, r)).map(|c| c.0);
    // 多张地图（design/map.md 第 9 节）：优先取当前地图上的实例，非当前地图时在行尾标明所在地图名。
    let inst = kb_domain::board::placed(snap, h.id)
        .find(|i| kb_domain::board::map_of(snap, i) == current_map)
        .or_else(|| kb_domain::board::placed(snap, h.id).next());
    if let Some(inst) = inst {
        let target_map = kb_domain::board::map_of(snap, inst);
        if target_map != current_map {
            h.region = Some(crate::crumbs::map_title(theme, snap, target_map));
            h.tag_color = None;
        } else if h.region_id == Some(kb_domain::shelf::ID) {
            h.region = None;
            h.tag_color = None;
        }
    }
}

fn decorate_hit(h: &mut Hit, snap: &Snapshot, theme: &Theme, current_map: Option<Id>) {
    if let Some(n) = snap.nodes.get(&h.id) {
        if is_book(n) {
            h.kind = "book".to_string();
        } else if let Some(book) = excerpt_book(snap, theme, n.id) {
            h.kind = "excerpt".to_string();
            if !h.snippet.starts_with(&book) {
                h.snippet = join_snippet(book, std::mem::take(&mut h.snippet));
            }
        }
    }
    resolve_region(h, snap, theme, current_map);
}

fn node_hit(snap: &Snapshot, theme: &Theme, current_map: Option<Id>, n: &kb_domain::Node, snippet: String) -> Hit {
    let inst = kb_domain::board::placed(snap, n.id)
        .find(|i| kb_domain::board::map_of(snap, i) == current_map)
        .or_else(|| kb_domain::board::placed(snap, n.id).next());
    let region_id = inst.map(|i| i.region);
    let region = region_id.and_then(|r| snap.regions.get(&r)).map(|r| r.name.clone());
    let mut h = Hit { id: n.id, title: n.title.clone(), snippet, kind: n.kind.clone(), region, region_id, tag_color: None };
    decorate_hit(&mut h, snap, theme, current_map);
    h
}

fn node_fuzzy_score(n: &kb_domain::Node, query: &str) -> Option<u32> {
    fuzzy_score(&n.title, &n.body, query).or_else(|| n.aliases.iter().filter_map(|a| fuzzy_score(a, "", query)).max())
}

/// 子序列模糊匹配（不分大小写）：`needle` 的每个字符按顺序出现在 `hay` 中即命中。
fn subseq(hay: &str, needle: &str) -> bool {
    let mut it = hay.chars();
    needle.chars().all(|nc| it.any(|hc| hc == nc))
}

/// 标题 + 正文的多词 / 子串 / 模糊子序列匹配打分：每个空白分词都必须命中标题或正文，返回越高越相关；不命中返回 None。
pub fn fuzzy_score(title: &str, body: &str, query: &str) -> Option<u32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(1);
    }
    let tl = title.to_lowercase();
    let bl = body.to_lowercase();
    let mut total = 0u32;
    for tok in q.split_whitespace() {
        if tl == tok {
            total += 140;
        } else if tl.starts_with(tok) {
            total += 120;
        } else if tl.contains(tok) {
            total += 100;
        } else if bl.contains(tok) {
            total += 60;
        } else if subseq(&tl, tok) {
            total += 40;
        } else if subseq(&bl, tok) {
            total += 20;
        } else {
            return None;
        }
    }
    Some(total)
}

/// 闪卡搜索结果的正文摘要：优先取命中词所在的那一行（清洗附件链接），否则回退到卡面摘要 / 附件名。
fn body_snippet(body: &str, query: &str) -> String {
    const CHARS: usize = 60;
    let first_tok = query.split_whitespace().next().unwrap_or("").to_lowercase();
    // 标题记号和附件链接代码都不上屏；先清洗再认命中词，挑出来的行里一定还看得见它。
    let hit = lead_lines(body, CHARS, |l| !first_tok.is_empty() && media::own_words(l).is_some_and(|w| w.to_lowercase().contains(&first_tok)))
        .into_iter()
        .find_map(|l| media::own_words(&l));
    let picked = hit.unwrap_or_else(|| {
        let (text, file) = kb_command::card_face(body, CHARS);
        if !text.is_empty() { text } else { file.unwrap_or_default() }
    });
    picked.chars().take(CHARS).collect()
}

/// text 里命中查询词（按空白分词、不分大小写；子串未命中时回退到按序字符高亮）的字节范围，已合并、从左到右。
pub fn marks(text: &str, query: &str) -> Vec<Range<usize>> {
    let (low, mut out): (String, Vec<Range<usize>>) = (text.to_lowercase(), Vec::new());
    // 转小写改了字节数（个别外文字母）就不标，免得范围落在字符中间。
    if low.len() != text.len() {
        return out;
    }
    for w in query.to_lowercase().split_whitespace() {
        let before = out.len();
        out.extend(low.match_indices(w).map(|(i, m)| i..i + m.len()));
        if out.len() == before && !w.is_empty() {
            let mut pos = 0usize;
            let mut sub = Vec::new();
            let mut ok = true;
            for nc in w.chars() {
                if let Some((rel, ch)) = low[pos..].char_indices().find(|&(_, c)| c == nc) {
                    let s = pos + rel;
                    let e = s + ch.len_utf8();
                    sub.push(s..e);
                    pos = e;
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                out.extend(sub);
            }
        }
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
    use serde_json::json;

    use super::{body_snippet, fuzzy_score, hits, marks};

    #[test]
    fn marks_merge_and_ignore_case() {
        assert_eq!(marks("Rust 与 rust 语言", "RUST 语言"), vec![0..4, 9..13, 14..20]);
        assert_eq!(marks("ab", "abc"), Vec::<std::ops::Range<usize>>::new());
        assert_eq!(marks("abcd", "ab bc"), vec![0..3]);
        assert_eq!(marks("梯度下降法", "梯降"), vec![0..3, 9..12]);
    }

    #[test]
    fn fuzzy_matches_partial_multiword_and_subsequence() {
        assert!(fuzzy_score("梯度下降", "沿着负梯度方向走", "梯").is_some());
        assert!(fuzzy_score("梯度下降", "沿着负梯度方向走", "梯降").is_some());
        assert!(fuzzy_score("梯度下降", "沿着负梯度方向走", "梯度 方向").is_some());
        assert!(fuzzy_score("梯度下降", "沿着负梯度方向走", "不存在").is_none());
    }

    #[test]
    fn search_snippets_strip_attachment_links() {
        let out = json!({
            "hits": [
                {
                    "id": kb_domain::Id(1).to_string(),
                    "title": "带附件笔记",
                    "snippet": "## 结论\n数据见 [土壤表](<../files/土壤 记录 (三月).pdf>) 第二页\n![](<../files/图.png>)",
                    "kind": "note"
                },
                {
                    "id": kb_domain::Id(2).to_string(),
                    "title": "纯附件卡",
                    "snippet": "[土壤表](<../files/土壤 记录 (三月).pdf>)",
                    "kind": "note"
                }
            ]
        });
        let got = hits(&out);
        assert_eq!(got.len(), 2);
        assert!(!got[0].snippet.contains("../files/"), "全局搜索摘要不应露出链接代码：{}", got[0].snippet);
        assert_eq!(got[0].snippet, "结论 数据见 土壤表 第二页");
        assert!(!got[1].snippet.contains("../files/"), "纯附件卡搜索摘要不应露出链接代码：{}", got[1].snippet);
        assert_eq!(got[1].snippet, "土壤 记录 (三月).pdf");

        let body = "## 1 · 我\n\n数据见 [土壤表](<../files/土壤 记录 (三月).pdf>) 第二页\n\n![](<../files/图.png>)\n";
        let s1 = body_snippet(body, "土壤表");
        assert!(!s1.contains("../files/"), "闪卡搜索命中行不应露出链接代码：{s1}");
        assert_eq!(s1, "数据见 土壤表 第二页");
        let s2 = body_snippet(body, "未命中正文");
        assert!(!s2.contains("../files/"), "闪卡搜索回退摘要不应露出链接代码：{s2}");
        assert!(s2.starts_with("1 · 我 数据见 土壤表"));
        let only = "![](<../files/阳台 照片 (1).png>)\n";
        assert_eq!(body_snippet(only, "阳台"), "阳台 照片 (1).png");
    }

    #[test]
    fn quick_access_lists_boards_recent_cards_books_and_excerpts() {
        use kb_domain::{Excerpt, Id, Instance, Node, Region, Relation, RelationKind, Snapshot, Status, board, excerpt, shelf};

        let mut snap = Snapshot { rev: 1, ..Snapshot::default() };
        let r = Id(1);
        snap.regions.insert(r, Region { id: r, name: "main".into(), bounds: [0.0; 4], style: None, page: None });
        snap.regions.insert(shelf::ID, shelf::region());
        snap.nodes.insert(Id(10), Node { id: Id(10), kind: board::KIND.into(), status: Status::Confirmed, title: "阅读白板".into(), body: String::new(), aliases: Vec::new() });
        snap.instances.push(Instance { id: Id(100), node: Id(10), region: r, parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None });
        snap.nodes.insert(Id(20), Node { id: Id(20), kind: "note".into(), status: Status::Confirmed, title: "置身事内".into(), body: "[置身事内](../files/zhishenshinei.epub)\n".into(), aliases: Vec::new() });
        snap.nodes.insert(Id(30), Node { id: Id(30), kind: "note".into(), status: Status::Confirmed, title: String::new(), body: "> 事在人为\n".into(), aliases: Vec::new() });
        snap.props.insert(Id(30), vec![(excerpt::KEY.into(), Excerpt { page: Some(3), cfi: None, turn: None, rects: Vec::new(), quote: String::new(), at: "2026-12-01".into(), color: None }.raw())]);
        snap.relations.push(Relation::new(Id(30), Id(20), RelationKind::Semantic(excerpt::RELATION.into())));

        let theme = kb_theme::load(&[]).unwrap();
        let mut s = super::Search::default();
        s.show(false);
        assert!(s.sync_local(&snap, &theme, None));
        assert!(!s.sync_local(&snap, &theme, None), "重复帧不应重复重建");
        assert_eq!(s.areas.len(), 1);
        assert_eq!(s.areas[0].title, "阅读白板");
        assert_eq!(s.hits.len(), 2);
        let book_hit = s.hits.iter().find(|h| h.id == Id(20)).unwrap();
        assert_eq!(book_hit.kind, "book");
        let excerpt_hit = s.hits.iter().find(|h| h.id == Id(30)).unwrap();
        assert_eq!(excerpt_hit.kind, "excerpt");
        assert!(excerpt_hit.snippet.contains("置身事内"), "摘录摘要应带所属书名：{}", excerpt_hit.snippet);

        // 输入关键字立即本地模糊命中书名，且 due() 清回空串后重新填回快捷访问。
        s.query = "置身".into();
        assert!(s.sync_local(&snap, &theme, None));
        assert!(s.hits.iter().any(|h| h.id == Id(20)));
        assert_eq!(s.due().as_deref(), Some("置身"));
        s.query.clear();
        assert_eq!(s.due(), None);
        assert!(s.sync_local(&snap, &theme, None));
        assert_eq!(s.areas.len(), 1);
    }
}
