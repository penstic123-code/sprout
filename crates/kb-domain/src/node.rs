//! 节点：一篇 Markdown 笔记在内存里的样子（plan.md 3.2）。

use serde::{Deserialize, Serialize};

use crate::Id;

/// 普通笔记的 kind：新建卡没说种类时就是它。
pub const NOTE: &str = "note";

/// 卡片状态（design/data.md 3.2）。merged / superseded 由自动整理写（design/organize.md 去重、过时），
/// 带着指向：被并进哪张、被哪张取代。文件保留，撤销即恢复。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Draft,
    Confirmed,
    Merged { into: Id },
    Superseded { by: Id },
}

impl Status {
    /// frontmatter 的 `status:`、主题 `[status.<名>]`、概要和工具结果里用的词。
    pub fn word(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Confirmed => "confirmed",
            Self::Merged { .. } => "merged",
            Self::Superseded { .. } => "superseded",
        }
    }

    /// 被合并或被取代：不再参与整理（候选、聚类），白板上淡化。
    pub fn retired(self) -> bool {
        matches!(self, Self::Merged { .. } | Self::Superseded { .. })
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Node {
    pub id: Id,
    /// 节点类型（note、task、topic……）。主题按它找 `[kind.<kind>]` 的外观。
    pub kind: String,
    pub status: Status,
    pub title: String,
    pub body: String,
    /// frontmatter `aliases`：同义词，标题自动链接也按它们匹配（design/chat-ai.md 标题自动链接）。
    #[serde(default)]
    pub aliases: Vec<String>,
}

impl Node {
    /// 给 AI、检索看的"这张卡叫什么"：标题；没写标题（新卡可以空着）就拿正文第一行当内容。界面上的空标题另有规则（kb-theme untitled.rs）。
    pub fn gist(&self) -> &str {
        if self.title.trim().is_empty() { self.body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("") } else { &self.title }
    }

    /// "标题 + 正文"的哈希：概念表和要点表（design/tokens.md 第 6 节）都用它判断卡有没有改过，只此一份。
    pub fn text_hash(&self) -> u64 {
        crate::fnv64(&format!("{}\n{}", self.title, self.body))
    }
}

/// frontmatter 里软件自己认的字段（kb-store md.rs 读写），其余都是属性。
pub const RESERVED_KEYS: &[&str] = &["id", "kind", "status", "merged_into", "superseded_by", "title", "aliases", "relations", "children"];
