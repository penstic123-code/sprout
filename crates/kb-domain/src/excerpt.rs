//! 摘录的出处（design/reading.md 第 3 节）：frontmatter 字段 `excerpt_at`，单行 JSON，只记**位置**；
//! 书是谁由 `excerpt_of` 关系说。字段不叫 `source`（Obsidian 常用）。
//! 它躺在笔记的属性里（`Props`，原文一字不改写回），类型只在这里认：存储层建索引、命令层写入都经它。

use serde::{Deserialize, Serialize};

use crate::Props;

/// frontmatter 里的字段名。
pub const KEY: &str = "excerpt_at";
/// 摘录指向书卡的关系类型。
pub const RELATION: &str = "excerpt_of";

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Excerpt {
    /// PDF 页码（从 1 数）；和 `cfi` 二选一。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<u32>,
    /// EPUB 的标准 CFI。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cfi: Option<String>,
    /// PDF 的矩形 [x, y, w, h]，页面自己的坐标（点）；EPUB 为空。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rects: Vec<[f32; 4]>,
    /// 选中文字和前后一小段：书换了版本、CFI 解不开时按它找回位置。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub quote: String,
    /// 摘录日期 `YYYY-MM-DD`。
    pub at: String,
}

impl Excerpt {
    /// 属性原文（冒号后面的部分，带一个前导空格，和 `md_props::render` 的写法对上）。
    pub fn raw(&self) -> String {
        format!(" {}", serde_json::to_string(self).expect("Excerpt 必能转 JSON"))
    }

    /// 从属性里读；没有这个字段，或手改坏了读不出，都是 None。
    pub fn of(props: &Props) -> Option<Excerpt> {
        let (_, raw) = props.iter().find(|(k, _)| k == KEY)?;
        serde_json::from_str(raw.trim()).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 属性往返() {
        let e = Excerpt { page: Some(12), cfi: None, rects: vec![[72.0, 410.5, 380.2, 14.0]], quote: "前后 \"各\" 一小段".into(), at: "2026-11-25".into() };
        assert_eq!(Excerpt::of(&vec![(KEY.into(), e.raw())]), Some(e));
        assert_eq!(Excerpt::of(&vec![(KEY.into(), " 坏的".into())]), None);
    }
}
