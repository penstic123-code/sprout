//! 导入来源：一张卡是哪一次导入、从哪来的（design/properties.md「导入来源」）。
//! 存成一个普通属性（frontmatter 的 `imported`），所以跟着 Markdown 走，删掉数据库从笔记重建也还在，不另开 SQLite 表。
//! 键名、写法、读法只在这一处：kb-import 写，目录视图读。这里只记库外的相对名字，绝对路径和用户名不进笔记。

use serde::{Deserialize, Serialize};

use crate::{prop, Props};

pub const KEY: &str = "imported";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum From {
    /// 拖进来或选的最外层是文件夹。
    Folder,
    /// 单个文件。
    File,
    /// 别的 AI 的对话导出里的一段对话。
    Chat,
    /// 投递口自动收的。
    Drop,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Origin {
    /// 哪一次导入（一个 ULID，同一次里的卡相同）。
    pub batch: String,
    /// 那次导入的本机时间 `YYYY-MM-DDTHH:MM`。
    pub at: String,
    pub from: From,
    /// 拖进来的最外层名字：文件夹名；单个文件是文件名。
    pub root: String,
    /// 最外层文件夹在电脑上位置的指纹（只有文件夹有）：同一个文件夹再导一次归到一起，不同位置的同名文件夹分开。
    /// 只存指纹，路径本身不进笔记。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub place: String,
    /// 在最外层里面的相对路径（`/` 分隔，带文件名）；对话是导出文件的路径。
    pub path: String,
    /// 对话开始的日期 `YYYY-MM-DD`（只有对话有，导出里没写时间就没有）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

impl Origin {
    /// 属性的值（一段 JSON 文字）：`set_property` 的 `value` 直接给它。
    pub fn text(&self) -> String {
        serde_json::to_string(self).expect("Origin 必能转 JSON")
    }

    /// frontmatter 里的原文：和 `set_property` 写出的一样（同一个 `prop::text_raw`）。
    pub fn raw(&self) -> String {
        prop::text_raw(&self.text())
    }

    /// 从属性里读；没有、或被手改坏了是 None。
    pub fn of(props: &Props) -> Option<Origin> {
        Origin::parse(prop::get(props, KEY)?)
    }

    pub fn parse(raw: &str) -> Option<Origin> {
        match prop::value(raw) {
            prop::Value::Text(s) => serde_json::from_str(&s).ok(),
            _ => None,
        }
    }

    /// 在最外层里面经过的各层文件夹（只有文件夹导入有层次）。
    pub fn folders(&self) -> impl Iterator<Item = &str> {
        let inside = self.path.rsplit_once('/').map_or("", |(f, _)| f);
        inside.split('/').filter(|s| !s.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_frontmatter_round_trip_with_awkward_names() {
        let o = Origin { batch: "01J".into(), at: "2026-11-30T14:05".into(), from: From::Folder, root: "读书 笔记: #1".into(), place: "ab".into(), path: "子 夹/\"甲\".md".into(), date: None };
        let head = format!("{KEY}:{}", o.raw());
        let props: Props = crate::frontmatter::fields(&head).into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        assert_eq!(Origin::of(&props), Some(o.clone()));
        assert_eq!(o.folders().collect::<Vec<_>>(), ["子 夹"]);
        assert_eq!(Origin::of(&vec![(KEY.into(), " 坏的".into())]), None);
    }
}
