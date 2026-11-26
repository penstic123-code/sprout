//! 四种关系（design/data.md 3.2）。各存一处：引用在正文，语义和包含在 frontmatter，空间父级在 SQLite。
//! 语义关系另有状态（design/organize.md 自动连接）：AI 提议的是 suggested，用户确认或拒绝后变 confirmed / rejected。

use serde::{Deserialize, Serialize};

use crate::{Actor, Id};

#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    /// 正文里的 [[双链]]。
    Reference,
    /// 带类型的有向边，类型名如 supports。
    Semantic(String),
    /// 包含（多父 DAG）。
    Contains,
}

impl RelationKind {
    /// 树形结构（包含）：线很密、成层，走折线；其余（引用、语义关系）稀疏，可以画成弧线。
    pub fn is_structure(&self) -> bool {
        matches!(self, Self::Contains)
    }

    /// 主题里 `[edge.<名>]` 用的名字。
    pub fn theme_key(&self) -> &'static str {
        match self {
            Self::Reference => "reference",
            Self::Semantic(_) => "semantic",
            Self::Contains => "contains",
        }
    }
}

/// 关系的状态。没写的（旧文件、用户手建的）都是 confirmed。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationStatus {
    Suggested,
    #[default]
    Confirmed,
    /// 被用户拒绝：留在 frontmatter 里当记忆，不画、不再提议，除非来源笔记的正文变了。
    Rejected,
}

impl RelationStatus {
    /// frontmatter、主题 `[edge.status.<名>]`、工具结果里用的词。
    pub fn word(self) -> &'static str {
        match self {
            Self::Suggested => "suggested",
            Self::Confirmed => "confirmed",
            Self::Rejected => "rejected",
        }
    }

    pub fn from_word(w: &str) -> Option<Self> {
        [Self::Suggested, Self::Confirmed, Self::Rejected].into_iter().find(|s| s.word() == w)
    }
}

/// 提议的来源：谁提的、哪个模型、多有把握、凭哪句话、当时来源笔记正文的版本。
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Source {
    pub by: Actor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// 0–1，越大越有把握；每张卡建议满了时靠它决定留谁。
    pub confidence: f32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub evidence: String,
    /// 来源笔记正文的版本（`body_version`）：拒绝后正文没变就不再提议。
    pub version: String,
}

/// 正文的内容版本：FNV-1a 64 位，十六进制。不用标准库的哈希，因为它不保证跨版本稳定，而这个值写在文件里。
pub fn body_version(body: &str) -> String {
    format!("{:016x}", fnv64(body))
}

/// FNV-1a 64 位：存下来的哈希（正文版本、块哈希、附件内容哈希）都用它，所以只此一份，结果不许变。
pub fn fnv64(s: &str) -> u64 {
    fnv64_bytes(s.as_bytes())
}

/// 同一个哈希，算任意字节（附件文件的内容哈希，`extract` 表按它存）。
pub fn fnv64_bytes(b: &[u8]) -> u64 {
    fnv64_parts(&[b])
}

/// 几段字节接起来的哈希，结果同 `fnv64_bytes(拼好的)`，但不拼：大文件（投递口收下的视频）不必为了算哈希再复制一份。
pub fn fnv64_parts(parts: &[&[u8]]) -> u64 {
    parts.iter().flat_map(|p| p.iter()).fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Relation {
    pub from: Id,
    pub to: Id,
    pub kind: RelationKind,
    /// 旧的操作日志里没有这一项，读出来是 confirmed。
    #[serde(default)]
    pub status: RelationStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// 用户给这条线写的说明（白板上线中间的小字）；旧数据没有，读出来是 None。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Relation {
    /// 已确认、没有来源记录的关系（用户手建、双链、包含）。
    pub fn new(from: Id, to: Id, kind: RelationKind) -> Relation {
        Relation { from, to, kind, status: RelationStatus::Confirmed, source: None, note: None }
    }

    /// 同一条边（两头和类型都一样），不管状态。
    pub fn same_edge(&self, from: Id, to: Id, kind: &RelationKind) -> bool {
        self.from == from && self.to == to && self.kind == *kind
    }

    /// 画、检索、概要里该出现：被拒绝的不算。
    pub fn live(&self) -> bool {
        self.status != RelationStatus::Rejected
    }

    /// 值得走、值得算：已确认的，或把握不低于 `min` 的建议（检索扩展、整理的亲近度共用）。
    pub fn trusted(&self, min: f32) -> bool {
        match self.status {
            RelationStatus::Confirmed => true,
            RelationStatus::Suggested => self.confidence() >= min,
            RelationStatus::Rejected => false,
        }
    }

    /// 给人看的理由：来源的证据句。机器标记（`from: chat…` 这类 `from:` 开头的来源记号）不是人话，不算。
    pub fn reason(&self) -> Option<&str> {
        self.source.as_ref().map(|s| s.evidence.trim()).filter(|e| !e.is_empty() && !e.starts_with("from:"))
    }

    pub fn confidence(&self) -> f32 {
        self.source.as_ref().map_or(0.0, |s| s.confidence)
    }
}
