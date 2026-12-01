//! 区域色的唯一入口：按区域 id 查样式、再走 `Theme::region_solid` / `region_tint`。页、搜索、聊天、视图色签都问这里，不各自拼 `snap.regions.get(..)?.style`。

use kb_domain::{Id, Snapshot};
use kb_theme::{Rgba, Theme};

pub fn solid(theme: &Theme, snap: &Snapshot, region: Id) -> Option<Rgba> {
    theme.region_solid(snap.regions.get(&region)?.style.as_deref())
}

/// 区域样式里写的色板名（卡包、卡面取色用）。
pub fn tint(theme: &Theme, snap: &Snapshot, region: Id) -> Option<String> {
    theme.region_tint(snap.regions.get(&region)?.style.as_deref())
}
