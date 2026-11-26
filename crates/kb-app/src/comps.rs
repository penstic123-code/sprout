//! 页面上的组件解析（design/views.md「性能」，同 views.rs 的后台出数）：快照换了才在后台线程上把页面里的组件解析一遍
//! （关系白板的布局也在这时算），界面每帧只按组件 id 取。算好前照旧画上一份。白板上的组件不在这里：白板的后台缓存
//! （kb-scene space.rs）自己解析；聊天里的组件卡在预览的后台线程上画（chat/preview.rs）。

use std::{collections::HashMap, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::components::{self, Component};

use crate::background::Keyed;

/// 解析好的组件，按组件 id。
pub type Parsed = HashMap<Id, Arc<dyn Component>>;

#[derive(Default)]
pub struct Comps {
    /// key = 快照版本。
    work: Keyed<u64, Arc<Parsed>>,
    parsed: Arc<Parsed>,
    asked: Option<u64>,
}

impl Comps {
    /// 每帧调：快照换了就交一份活，算好了就换上；wake 在算好后叫界面重画。
    pub fn tick(&mut self, snap: &Arc<Snapshot>, wake: impl FnOnce() + Send + 'static) {
        if let Some(done) = self.work.take(&snap.rev) {
            self.parsed = done;
        }
        if self.asked == Some(snap.rev) {
            return;
        }
        self.asked = Some(snap.rev);
        let snap = snap.clone();
        self.work.submit_waking(snap.rev, move || Arc::new(parse(&snap)), wake);
    }

    pub fn parsed(&self) -> &Parsed {
        &self.parsed
    }
}

/// 快照里页面上的组件全部解析一遍（后台跑；离屏截图当场跑）。不认识的种类、坏数据不收（不画）。
pub fn parse(snap: &Snapshot) -> Parsed {
    let on_page = |region: &Id| snap.regions.get(region).is_some_and(|r| r.page.is_some());
    snap.components.values().filter(|c| on_page(&c.region)).filter_map(|c| Some((c.id, components::parse(&c.kind, &c.data)?))).collect()
}
