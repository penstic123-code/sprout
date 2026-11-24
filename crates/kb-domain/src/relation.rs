//! 四种关系（plan.md 3.2）。各存一处：引用在正文，语义和包含在 frontmatter，空间父级在 SQLite。

use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    /// 正文里的 [[双链]]。
    Reference,
    /// 带类型的有向边，类型名如 supports。
    Semantic(String),
    /// 包含（多父 DAG）。
    Contains,
    /// 空间父级（树）。
    SpatialParent,
}

impl RelationKind {
    /// 主题里 `[edge.<名>]` 用的名字。
    pub fn theme_key(&self) -> &'static str {
        match self {
            Self::Reference => "reference",
            Self::Semantic(_) => "semantic",
            Self::Contains => "contains",
            Self::SpatialParent => "spatial_parent",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Relation {
    pub from: Id,
    pub to: Id,
    pub kind: RelationKind,
}
