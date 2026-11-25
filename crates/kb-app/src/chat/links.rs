//! 标题自动链接在聊天栏的接线：从快照建匹配规则（标题集合没变就不重建；指纹和建自动机都在后台，不占界面线程），给 kb-ui 当 `Links`，
//! 记着点开的是哪张卡、预览取什么字。匹配规则在 `kb_domain::TitleLinks`；画法在 kb-ui（链接样子 `[ui.title_link]`、
//! 预览面板 `[ui.link_preview]`）；设置在 `assets/link/defaults.toml`，知识库的 `settings.toml` 的 `[link]` 覆盖。

use std::{path::Path, sync::Arc};

use kb_domain::{Id, Snapshot, TitleLinks};
use kb_scene::draw::Rect;

use crate::background::Latest;

const DEFAULTS: &str = include_str!("../../../../assets/link/defaults.toml");

pub struct Links {
    titles: Arc<TitleLinks>,
    min_chars: usize,
    preview_lines: usize,
    /// 点开的那张卡和它的链接在屏幕上的位置。
    open: Option<(Id, Rect)>,
    /// 最近交去核对的快照版本：版本没变就不再逐张算指纹（每帧都调 sync，一万张卡每帧扫一遍是界面线程上和数据量成正比的活）。
    seen: Option<u64>,
    /// 最近取回的结果是哪个版本的（和 seen 不同就是还在算）。
    taken: Option<u64>,
    /// 后台核对 / 重建的结果（版本，规则）：每次都是完整结果，不依赖交活时的旧规则，所以中途被盖掉、先后到达都不会错位。
    work: Latest<(u64, Arc<TitleLinks>)>,
}

impl Default for Links {
    fn default() -> Self {
        Self::new(None)
    }
}

impl Links {
    /// vault 为 None：只用默认值。
    pub fn new(vault: Option<&Path>) -> Self {
        let all = kb_settings::load(DEFAULTS, vault).expect("[link] 默认设置");
        let get = |k: &str| all.get("link").and_then(|t| t.get(k)).and_then(|v| v.as_integer()).unwrap_or(1).max(1) as usize;
        Self { titles: Arc::default(), min_chars: get("min_chars"), preview_lines: get("preview_lines"), open: None, seen: None, taken: None, work: Latest::default() }
    }

    /// 取后台的结果；快照换了就交一份新的去核对：标题集合变了才重建（每次拖卡片版本都变，但标题没变）。
    pub fn sync(&mut self, snap: &Arc<Snapshot>) {
        if let Some(done) = self.work.take() {
            self.taken = Some(done.0);
            self.titles = done.1.clone();
        }
        if self.seen.replace(snap.rev) == Some(snap.rev) {
            return;
        }
        let (snap, min_chars, old) = (snap.clone(), self.min_chars, self.titles.clone());
        self.work.submit(move || {
            let same = TitleLinks::fingerprint(snap.nodes.values(), min_chars) == old.print();
            (snap.rev, if same { old } else { Arc::new(TitleLinks::build(snap.nodes.values(), min_chars)) })
        });
    }

    /// 后台还在核对（最近交的版本还没取回）。
    pub fn busy(&self) -> bool {
        self.taken != self.seen
    }

    pub fn print(&self) -> u64 {
        self.titles.print()
    }

    /// 给 kb-ui 的规则：一段文字 → （起、止字节，卡片序号）。
    pub fn find(&self, text: &str) -> Vec<(usize, usize, u32)> {
        self.titles.find(text, None).iter().map(|l| (l.start, l.end, l.card)).collect()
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
