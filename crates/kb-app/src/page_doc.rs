//! 页上那份东西（kb-scene `page::Doc`：解析好的正文、照片比例、路径）在后台取，界面线程不读盘。
//! 编辑页和聚焦看各拿一份（page_view.rs、focus_view.rs），取法只有这一处：快照、主题、笔记变了就交后台重取，取回之前照旧画上一份。

use std::{path::Path, sync::Arc};

use kb_domain::{Id, Mentions, Snapshot};
use kb_scene::page::Doc;
use kb_theme::Theme;

use crate::{background::Keyed, crumbs, page_view::Origin};

/// 页上那份东西是给谁算的：笔记、快照版本、主题版本、自动链接那份的地址（白板缓存重建后反链变了要重取）。
type Key = (Id, u64, u64, usize);

#[derive(Default)]
pub struct DocFetch {
    /// 后台取的页（笔记不在了是 None）。
    docs: Keyed<Key, Option<Arc<Doc>>>,
    /// 交给后台用的主题（主题版本变了才再拷一份）。
    theme: Option<Arc<Theme>>,
    doc: Option<Arc<Doc>>,
    /// doc 是给哪个 key 算的；asked 是交出去还没回来的。
    key: Option<Key>,
    asked: Option<Key>,
}

impl DocFetch {
    pub fn doc(&self) -> Option<&Arc<Doc>> {
        self.doc.as_ref()
    }

    /// 换了一篇笔记：上一篇的页不再画（还在路上的旧活回来时按 key 丢掉）。
    pub fn clear(&mut self) {
        (self.doc, self.key) = (None, None);
    }

    /// 交了还没取回，且得自己轮询（窗口里结果会叫醒重画，不用每帧问）。
    pub fn busy(&self) -> bool {
        crate::background::polling() && self.docs.busy()
    }

    /// 每帧：要的不是手里这份就交后台，取回了就换上。返回 false = 笔记被删了。
    pub fn poll(&mut self, node: Id, origin: Origin, snap: &Arc<Snapshot>, theme: &Theme, mentions: Option<&Arc<Mentions>>, root: Option<&Path>) -> bool {
        let want = (node, snap.rev, theme.version, mentions.map_or(0, |m| Arc::as_ptr(m) as usize));
        let mentions = mentions.cloned();
        if self.key != Some(want) && self.asked != Some(want) {
            if self.theme.as_ref().is_none_or(|t| t.version != theme.version) {
                self.theme = Some(Arc::new(theme.clone()));
            }
            let (snap, theme, root) = (snap.clone(), self.theme.clone().expect("刚拷过"), root.map(Path::to_path_buf));
            let inst = match origin {
                Origin::Card(i) => Some(i),
                _ => None,
            };
            self.asked = Some(want);
            self.docs.submit_waking(want, move || {
                // 路径小字：从这张卡往上找它的各层框，名字和白板位置栏同一份（crumbs::names）。
                let mut path: Vec<Id> = std::iter::successors(inst.and_then(|i| snap.instance(i)), |i| i.parent.and_then(|p| snap.instance(p))).map(|i| i.id).collect();
                path.reverse();
                let crumbs = if origin == Origin::Inbox { vec![crate::page::INBOX.to_string()] } else { crumbs::names(&snap, &path) };
                // 照片的画面比例只读文件头（几 KB），比例先定，后台解码完版面不跳。
                let mut aspect = |src: &str| root.as_ref().and_then(|r| image::image_dimensions(r.join(src)).ok()).map(|(w, h)| w as f32 / h as f32);
                Doc::build(&snap, &theme, &mentions.unwrap_or_default(), node, inst, crumbs, &mut aspect).map(Arc::new)
            }, crate::background::ui_wake());
        }
        match self.docs.take(&want) {
            Some(None) => false,
            Some(Some(doc)) => {
                (self.doc, self.key, self.asked) = (Some(doc), Some(want), None);
                true
            }
            None => true,
        }
    }
}
