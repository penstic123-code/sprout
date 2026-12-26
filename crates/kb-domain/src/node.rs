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
    /// 在废纸篓里（paperdesk 扔的；格式见 design/data.md 3.2）：`at` 是扔进去那天，自 1970-01-01 起的整数天。
    /// 主线不扔、也不找回，只认得它：retired，各处列活卡的地方都不列。
    Trashed { at: i32 },
}

impl Status {
    /// frontmatter 的 `status:`、主题 `[status.<名>]`、概要和工具结果里用的词。
    pub fn word(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Confirmed => "confirmed",
            Self::Merged { .. } => "merged",
            Self::Superseded { .. } => "superseded",
            Self::Trashed { .. } => "trashed",
        }
    }

    /// 被合并、被取代或在废纸篓里：不再参与整理（候选、聚类）、视图、导出、标题自动链接，白板上淡化。
    pub fn retired(self) -> bool {
        matches!(self, Self::Merged { .. } | Self::Superseded { .. } | Self::Trashed { .. })
    }

    /// 已经不是一张卡了（并进了别的卡，或被扔掉）：检索、AI 列卡和联想都不出它。被取代的还在白板上，照常出现。
    pub fn gone(self) -> bool {
        matches!(self, Self::Merged { .. } | Self::Trashed { .. })
    }
}

/// 自 1970-01-01 起的天数 → `YYYY-MM-DD`（`trashed_at` 的写法；和 paperdesk 同一种算法，两边写出的字节一样）。
pub fn day_to_date(day: i32) -> String {
    let z = day as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

/// `YYYY-MM-DD` → 自 1970-01-01 起的天数；写得不对返回 None。
pub fn date_to_day(date: &str) -> Option<i32> {
    let mut it = date.trim().splitn(3, '-');
    let (y, m, d): (i64, i64, i64) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    i32::try_from(era * 146_097 + doe - 719_468).ok()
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
    /// 算不算"一张能被找到的卡"：检索、列卡、联想、标题自动链接只认这一处。已并走 / 扔掉的不算；主地图的名片（`board::MAIN`）只是记名字和底纹，也不算。
    pub fn findable(&self) -> bool {
        !self.status.gone() && self.kind != crate::board::MAIN
    }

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
pub const RESERVED_KEYS: &[&str] = &["id", "kind", "status", "merged_into", "superseded_by", "trashed_at", "title", "aliases", "relations", "children"];
