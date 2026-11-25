//! 图算法（design/organize.md 涌现主题、design/space.md 枢纽怎么来）：纯函数，id 和带权边进，分组出。不碰快照、不写库；
//! 用哪些边、权重多少、阈值多少由调用方（kb-ai 的整理）按设置决定。

mod community;
mod pivot_level;
mod pivots;
mod topics;

pub use community::communities;
pub use pivots::{pivots, Member, Pivot, PivotRules, Seed};
pub use topics::{match_topics, Existing, Proposal, TopicRules};
