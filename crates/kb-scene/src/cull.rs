//! 白板的后台缓存（roadmap P8 包 ①、design/space-build.md「两层裁剪」）：嵌套空间（space.rs）和只随快照、主题变的派生数据（basis.rs）。
//! 是（快照、主题）的纯函数：`Job::run` 不碰白板，界面在后台线程上跑它（architecture.md 第 3 节），
//! 做好之前白板照旧画上一份缓存和它的快照——一万节点重建要几十毫秒，不能落在任何一帧里。
//! 键里没有缩放级别和聚焦：缩放不触发重建，聚焦是每帧的状态。设置 `[space]` 只在打开知识库时读，也不进键。

use std::sync::Arc;

use kb_domain::Snapshot;
use kb_theme::Theme;

use crate::{
    basis::Basis,
    space::{Config, SpaceView},
};

/// （主题版本、快照版本）。
pub type Key = (u64, u64);

pub struct Cull {
    pub key: Key,
    /// 缓存是按这份快照建的：下标都指向它，白板画的也是它。
    pub snap: Arc<Snapshot>,
    pub basis: Arc<Basis>,
    pub spaces: SpaceView,
}

/// 一次重建要的全部输入（都是拥有的，能送到别的线程）。
pub struct Job {
    pub key: Key,
    pub snap: Arc<Snapshot>,
    pub theme: Arc<Theme>,
    pub config: Config,
}

impl Job {
    pub fn run(self) -> Cull {
        let Job { key, snap, theme, config } = self;
        let basis = Arc::new(Basis::new(&snap, &theme));
        let spaces = SpaceView::new(&snap, &theme, &basis, config);
        Cull { key, snap, basis, spaces }
    }
}
