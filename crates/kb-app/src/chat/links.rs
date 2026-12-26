//! 标题自动链接在聊天栏的接线：匹配规则不自己建，用白板后台缓存那一份（`Mentions::titles`，mention.rs 说好的单一来源；
//! 标题集合没变不重建、指纹和建自动机都在后台），给 kb-ui 当 `Links`，记着点开的是哪张卡、预览取什么字。
//! 回话里 AI 写的 `[[#n]]`（短编号，同工具结果和概要）是明说的卡：画成那张卡此刻的标题，点了直接跳（不靠标题猜，标题写得不一样也认得出）；
//! 短编号换长 id 问命令线程一次（`Request::LongIds`），记下来。还没换回来的、卡已经没了的那一处不写字，屏上从不露出编号。
//! 白板页每帧交一次（`adopt`）；别的页面不交，沿用最后一份。匹配规则在 `kb_domain::TitleLinks`；画法在 kb-ui（链接样子 `[ui.title_link]`、
//! 预览面板 `[ui.link_preview]`）；设置在 `assets/link/defaults.toml`，知识库的 `settings.toml` 的 `[link]` 覆盖；由命令线程读（settings.rs），这里只收预览行数。

use std::{
    borrow::Cow,
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

use kb_domain::{Id, Snapshot, TitleLinks};
use kb_scene::draw::Rect;

use crate::settings::{LinkSettings, Settings};

pub struct Links {
    titles: Arc<TitleLinks>,
    preview_lines: usize,
    /// 点开的那张卡和它的链接在屏幕上的位置。
    open: Option<(Id, Rect)>,
    /// 短编号 → 长 id（库里没有这个号是 None），和还没问过的编号。
    known: HashMap<u32, Option<Id>>,
    wanted: BTreeSet<u32>,
    /// 这次打开的会话里 `[[#n]]` 写到的卡：（屏上写的标题，卡）。序号加 `NAMED` 交给 kb-ui 当链接的卡片序号。
    named: Vec<(String, Id)>,
}

/// `[[#n]]` 链接的卡片序号从这里起（标题自动链接的序号是 `TitleLinks` 里的下标，远小于它）。
const NAMED: u32 = 1 << 31;

impl Default for Links {
    /// 打开知识库前先用默认值；知识库的设置到了（`Reply::Opened`）再 `set`。
    fn default() -> Self {
        let link = Settings::load(None).expect("[link] 默认设置").link;
        Self { titles: Arc::default(), preview_lines: link.preview_lines, open: None, known: HashMap::new(), wanted: BTreeSet::new(), named: Vec::new() }
    }
}

impl Links {
    pub fn set(&mut self, link: &LinkSettings) {
        self.preview_lines = link.preview_lines;
    }

    /// 换成白板缓存里的规则（同一份就什么也不做）。
    pub fn adopt(&mut self, titles: &Arc<TitleLinks>) {
        if !Arc::ptr_eq(&self.titles, titles) {
            self.titles = titles.clone();
        }
    }

    /// 规则的指纹（kb-ui 排版缓存按它作废）：标题集合，加上 `[[#n]]` 认出了几张。
    pub fn print(&self) -> u64 {
        self.titles.print() ^ self.named.len() as u64
    }

    /// 给 kb-ui 的规则：一段文字 → （起、止字节，卡片序号）。`[[#n]]` 写到的卡的标题先认（最左最长），
    /// 标题自动链接只填它们中间的空。
    pub fn find(&self, text: &str) -> Vec<(usize, usize, u32)> {
        let mut hits: Vec<(usize, usize, u32)> = self.named.iter().enumerate().filter(|(_, (t, _))| !t.is_empty()).flat_map(|(k, (t, _))| text.match_indices(t.as_str()).map(move |(a, m)| (a, a + m.len(), NAMED | k as u32))).collect();
        hits.sort_by_key(|&(a, b, _)| (a, std::cmp::Reverse(b)));
        let mut out: Vec<(usize, usize, u32)> = Vec::with_capacity(hits.len());
        for h in hits {
            if out.last().is_none_or(|l| h.0 >= l.1) {
                out.push(h);
            }
        }
        let free = |a: usize, b: usize| !out.iter().any(|l| a < l.1 && l.0 < b);
        let titled: Vec<_> = self.titles.find(text, None).into_iter().filter(|l| free(l.start, l.end)).map(|l| (l.start, l.end, l.card)).collect();
        out.extend(titled);
        out.sort_unstable();
        out
    }

    /// 点的是 `[[#n]]` 写到的卡：返回它（直接跳）；标题自动链接是 None（出预览）。
    pub fn named(&self, card: u32) -> Option<Id> {
        (card & NAMED != 0).then(|| self.named.get((card & !NAMED) as usize).map(|(_, id)| *id)).flatten()
    }

    /// AI 的一段话在屏上的样子：`[[#n]]` 换成那张卡此刻的标题（认出的卡记进 `named`，`find` 把它标成链接）；
    /// 还没换回长 id 的记进待问，那一处先不写字；写到一半的 `[[#…`（还在流式）也先不写。没有 `[[#` 的原样用。
    pub fn show<'a>(&mut self, text: &'a str, snap: &Snapshot) -> Cow<'a, str> {
        if !text.contains("[[#") {
            return Cow::Borrowed(text);
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find("[[#") {
            out.push_str(&rest[..at]);
            let tail = &rest[at + 3..];
            let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
            match tail[digits..].strip_prefix("]]") {
                Some(after) if digits > 0 => {
                    if let Ok(n) = tail[..digits].parse::<u32>() {
                        out.push_str(&self.title_of(n, snap));
                    }
                    rest = after;
                }
                // 流式还没写完这一处：先不出（下一段到了再画）。
                None if tail.len() == digits || &tail[digits..] == "]" => return Cow::Owned(out),
                _ => {
                    out.push_str("[[#");
                    rest = tail;
                }
            }
        }
        out.push_str(rest);
        Cow::Owned(out)
    }

    /// 文字链接和待收闪卡共用同一张编号表。
    pub fn resolve(&mut self, n: u32) -> Option<Id> {
        if !self.known.contains_key(&n) {
            self.wanted.insert(n);
        }
        self.known.get(&n).copied().flatten()
    }

    /// 编号 n 的卡此刻的标题（没换回长 id 先记进待问，卡没了写空）。
    fn title_of(&mut self, n: u32, snap: &Snapshot) -> String {
        let Some((id, title)) = self.resolve(n).and_then(|id| snap.nodes.get(&id).map(|node| (id, node.title.clone()))) else { return String::new() };
        match self.named.iter_mut().find(|(_, i)| *i == id) {
            Some(slot) if slot.0 != title => slot.0.clone_from(&title),
            Some(_) => {}
            None => self.named.push((title.clone(), id)),
        }
        title
    }

    /// 待问的编号（问过就不再问：答案回来前记成 None 占位）。
    pub fn take_wanted(&mut self) -> Option<Vec<u32>> {
        if self.wanted.is_empty() {
            return None;
        }
        let ns: Vec<u32> = std::mem::take(&mut self.wanted).into_iter().filter(|n| !self.known.contains_key(n)).collect();
        for &n in &ns {
            self.known.insert(n, None);
        }
        (!ns.is_empty()).then_some(ns)
    }

    /// 命令线程换回来的长 id。
    pub fn found(&mut self, found: Vec<(u32, Option<Id>)>) {
        self.known.extend(found);
    }

    /// 换会话：上一个会话写到的卡不再当链接认（编号表留着，号码永远不变）。
    pub fn forget(&mut self) {
        self.named.clear();
    }

    pub fn open(&mut self, card: u32, from: Rect) {
        self.open = Some((self.titles.card(card), from));
    }

    pub fn close(&mut self) -> Option<Id> {
        self.open.take().map(|(id, _)| id)
    }

    /// 预览面板的内容：（标题，正文开头）和它贴着的位置。卡片没了（被删）就当没开。
    pub fn preview(&self, snap: &Snapshot) -> Option<(String, String, Rect)> {
        let (id, from) = self.open?;
        let n = snap.nodes.get(&id)?;
        let body = n.body.lines().map(|l| l.trim().trim_start_matches('#').trim()).filter(|l| !l.is_empty()).take(self.preview_lines).collect::<Vec<_>>().join(" ");
        Some((n.title.clone(), body, from))
    }
}
