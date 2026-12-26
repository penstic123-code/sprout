//! 白板的后台缓存（roadmap P8 包 ①、design/space-build.md「递归裁剪」）：嵌套空间（space.rs）和只随快照、主题变的派生数据（basis.rs）。
//! 是（快照、主题）的纯函数：`Job::run` 不碰白板，界面在后台线程上跑它（architecture.md 第 3 节），
//! 做好之前白板照旧画上一份缓存和它的快照——一万节点重建要几十毫秒，不能落在任何一帧里。
//! 键里没有缩放级别和聚焦：缩放不触发重建，聚焦是每帧的状态。设置 `[space]` 只在打开知识库时读，也不进键。

use std::sync::Arc;

use kb_domain::{LinkRule, Mentions, Snapshot};
use kb_theme::Theme;

use crate::{
    basis::Basis,
    space::{Config, SpaceView},
};

/// 图片的宽 / 高怎么查：src（知识库里的相对路径）→ 比例，读不出是 None。界面给（kb-app 读文件头、记住），在后台重建里调；
/// 卡多高要它（图整张放下，fit.rs）。离屏截图可以不给。
pub type Aspect = Arc<dyn Fn(&str) -> Option<f32> + Send + Sync>;

/// （主题版本、快照版本）。
pub type Key = (u64, u64);

pub struct Cull {
    pub key: Key,
    /// 缓存是按这份快照建的：下标都指向它，白板画的也是它。
    pub snap: Arc<Snapshot>,
    pub basis: Arc<Basis>,
    pub spaces: SpaceView,
    /// 按哪个自动链接门槛建的（门槛换了键不变也要重建）。
    pub link: Option<LinkRule>,
}

/// 一次重建要的全部输入（都是拥有的，能送到别的线程）。
pub struct Job {
    pub key: Key,
    pub snap: Arc<Snapshot>,
    pub theme: Arc<Theme>,
    pub config: Config,
    /// 自动链接的门槛（设置 `[link]`）；None = 还没拿到设置，不认关键词。
    pub link: Option<LinkRule>,
    /// 上一份缓存的自动链接：标题集合没变就沿用它的自动机（kb-domain mention.rs）。
    pub prev: Option<Arc<Mentions>>,
    pub aspect: Option<Aspect>,
}

impl Job {
    pub fn run(self) -> Cull {
        let Job { key, snap, theme, config, link, prev, aspect } = self;
        // 自动链接和反链和别的派生数据一样只随快照变，跟着这次重建在后台算；卡面要它认正文里的关键词。
        let mentions = Arc::new(link.map(|rule| Mentions::build(&snap, &rule, prev.as_deref())).unwrap_or_default());
        let basis = Arc::new(Basis::new(&snap, &theme, mentions, aspect.as_ref()));
        let spaces = SpaceView::new(&snap, &theme, &basis, config);
        Cull { key, snap, basis, spaces, link }
    }
}
