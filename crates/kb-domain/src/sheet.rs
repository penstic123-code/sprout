//! 表格组件的数据和纯规则（design/views.md「表格组件」）：格子是组件自己的数据，不是卡。存在 Component::data 里（kind = "sheet"）。
//! 格子存原文，类型每次读时按 properties.md 同一条"类型按值认"（`prop::value`）；画法和视图的 `table` 共用（kb-scene），命令在 kb-command update_sheet.rs。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    prop,
    view::{Feed, Row},
};

pub const KIND: &str = "sheet";

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Col {
    pub key: String,
    pub label: String,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct SheetRow {
    pub key: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cells: BTreeMap<String, String>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Sheet {
    pub title: String,
    pub cols: Vec<Col>,
    #[serde(default)]
    pub rows: Vec<SheetRow>,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Set {
    pub row: String,
    pub col: String,
    pub value: String,
}

/// 新列：key 不写就给一个没用过的。
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct NewCol {
    pub key: Option<String>,
    pub label: String,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
pub struct NewRow {
    pub key: Option<String>,
    #[serde(default)]
    pub cells: BTreeMap<String, String>,
}

#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
pub struct Remove {
    #[serde(default)]
    pub rows: Vec<String>,
    #[serde(default)]
    pub cols: Vec<String>,
}

/// 一次命令对表格的全部改动；顺序固定：加列、加行、改格子、拿掉。
#[derive(Clone, PartialEq, Debug, Default, Deserialize)]
pub struct Edits {
    #[serde(default)]
    pub add_cols: Vec<NewCol>,
    #[serde(default)]
    pub add_rows: Vec<NewRow>,
    #[serde(default)]
    pub set: Vec<Set>,
    #[serde(default)]
    pub remove: Remove,
}

fn fresh(prefix: &str, used: impl Iterator<Item = String> + Clone) -> String {
    (used.clone().count() + 1..).map(|n| format!("{prefix}{n}")).find(|k| !used.clone().any(|u| &u == k)).expect("无穷序列必有空位")
}

impl Sheet {
    pub fn apply(&mut self, e: Edits) -> Result<(), String> {
        for c in e.add_cols {
            let key = c.key.unwrap_or_else(|| fresh("c", self.cols.iter().map(|c| c.key.clone())));
            if self.cols.iter().any(|x| x.key == key) {
                return Err(format!("列 {key} 已经有了"));
            }
            self.cols.push(Col { key, label: c.label });
        }
        for r in e.add_rows {
            let key = r.key.unwrap_or_else(|| fresh("r", self.rows.iter().map(|r| r.key.clone())));
            if self.rows.iter().any(|x| x.key == key) {
                return Err(format!("行 {key} 已经有了"));
            }
            if let Some(bad) = r.cells.keys().find(|c| !self.has_col(c)) {
                return Err(format!("没有这一列：{bad}"));
            }
            self.rows.push(SheetRow { key, cells: r.cells });
        }
        for s in e.set {
            if !self.has_col(&s.col) {
                return Err(format!("没有这一列：{}", s.col));
            }
            let row = self.rows.iter_mut().find(|r| r.key == s.row).ok_or_else(|| format!("没有这一行：{}", s.row))?;
            // 空串 = 清空这一格。
            if s.value.is_empty() {
                row.cells.remove(&s.col);
            } else {
                row.cells.insert(s.col, s.value);
            }
        }
        if let Some(bad) = e.remove.rows.iter().find(|k| !self.rows.iter().any(|r| &r.key == *k)) {
            return Err(format!("没有这一行：{bad}"));
        }
        if let Some(bad) = e.remove.cols.iter().find(|k| !self.has_col(k)) {
            return Err(format!("没有这一列：{bad}"));
        }
        self.rows.retain(|r| !e.remove.rows.contains(&r.key));
        self.cols.retain(|c| !e.remove.cols.contains(&c.key));
        for r in &mut self.rows {
            r.cells.retain(|c, _| !e.remove.cols.contains(c));
        }
        Ok(())
    }

    fn has_col(&self, key: &str) -> bool {
        self.cols.iter().any(|c| c.key == key)
    }

    pub fn cell(&self, row: &str, col: &str) -> &str {
        self.rows.iter().find(|r| r.key == row).and_then(|r| r.cells.get(col)).map_or("", String::as_str)
    }

    /// 给表格画法的行：第一列当标题列，其余列是认好类型的属性；`heads` 带各列的显示名（视图的表格没有，列头就是属性名）。
    pub fn feed(&self) -> Feed {
        let first = self.cols.first().map(|c| c.key.as_str());
        let rows = self
            .rows
            .iter()
            .map(|r| Row {
                title: first.map(|k| r.cells.get(k).cloned().unwrap_or_default()).unwrap_or_default(),
                props: self.cols.iter().skip(1).filter_map(|c| r.cells.get(&c.key).map(|v| (c.key.clone(), prop::value(v)))).collect(),
                ..Row::default()
            })
            .collect();
        Feed { rows, columns: self.cols.iter().skip(1).map(|c| c.key.clone()).collect(), heads: self.cols.iter().map(|c| c.label.clone()).collect(), ..Feed::default() }
    }

    /// AI 每轮读的一行概要：标题、几行几列。
    pub fn summary(&self) -> String {
        format!("「{}」表格 {} 行 {} 列", self.title, self.rows.len(), self.cols.len())
    }
}
