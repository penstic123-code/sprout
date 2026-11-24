//! 动效：任何样式数值变化都按主题里的时长和缓动过渡（plan.md 5.7）。
//! 整个程序只有这里做插值；kb-scene、kb-ui 只给出"目标样式"。

pub mod ease;
pub mod table;

pub use table::Motion;
