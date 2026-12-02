//! 标题自动链接在聊天栏的接线：匹配规则不自己建，用白板后台缓存那一份（`Mentions::titles`，mention.rs 说好的单一来源；
//! 标题集合没变不重建、指纹和建自动机都在后台），给 kb-ui 当 `Links`，记着点开的是哪张卡、预览取什么字。
//! 白板页每帧交一次（`adopt`）；别的页面不交，沿用最后一份。匹配规则在 `kb_domain::TitleLinks`；画法在 kb-ui（链接样子 `[ui.title_link]`、
//! 预览面板 `[ui.link_preview]`）；设置在 `assets/link/defaults.toml`，知识库的 `settings.toml` 的 `[link]` 覆盖；由命令线程读（settings.rs），这里只收预览行数。

use std::sync::Arc;

use kb_domain::{Id, Snapshot, TitleLinks};
use kb_scene::draw::Rect;

use crate::settings::{LinkSettings, Settings};

pub struct Links {
    titles: Arc<TitleLinks>,
    preview_lines: usize,
    /// 点开的那张卡和它的链接在屏幕上的位置。
    open: Option<(Id, Rect)>,
}

impl Default for Links {
    /// 打开知识库前先用默认值；知识库的设置到了（`Reply::Opened`）再 `set`。
    fn default() -> Self {
        let link = Settings::load(None).expect("[link] 默认设置").link;
        Self { titles: Arc::default(), preview_lines: link.preview_lines, open: None }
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
