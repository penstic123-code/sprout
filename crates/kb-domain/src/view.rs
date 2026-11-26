//! 视图组件的数据和纯规则（design/views.md）：一条查询 × 一种画法。存在 Component::data 里（kind = "view"）。
//! 视图只存"查什么、怎么画"，不存卡的数据；出行在 kb-command view_rows.rs，画法在 kb-scene，命令在 kb-command update_view.rs。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{prop::{Query, Value}, Id};

pub const KIND: &str = "view";

/// 画法：切换画法只改这一个字段。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    List,
    Table,
    Board,
    Gallery,
    Matrix,
    Timeline,
    Calendar,
    Tree,
}

pub const SHOWS: [Show; 8] = [Show::List, Show::Table, Show::Board, Show::Gallery, Show::Matrix, Show::Timeline, Show::Calendar, Show::Tree];

impl Show {
    /// 序列化名，也是命令参数的取值。
    pub fn key(self) -> &'static str {
        match self {
            Show::List => "list",
            Show::Table => "table",
            Show::Board => "board",
            Show::Gallery => "gallery",
            Show::Matrix => "matrix",
            Show::Timeline => "timeline",
            Show::Calendar => "calendar",
            Show::Tree => "tree",
        }
    }
}

/// 日历的月 / 周 / 日、时间线的默认跨度。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Span {
    Month,
    Week,
    Day,
}

pub const SPANS: [&str; 3] = ["month", "week", "day"];

/// 行从哪来。现在只有卡；进度组件、待确认提议（design/views.md「另外两种来源」）由 VW8 加。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Cards,
}

/// 查什么：存好的名字（`view`，如 today）加上直接写的条件，规则同命令 `query`。
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Selector {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<String>,
    #[serde(flatten)]
    pub query: Query,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct View {
    pub title: String,
    #[serde(default)]
    pub source: Source,
    #[serde(default)]
    pub query: Selector,
    pub show: Show,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
    /// 这个视图自己的字段名：规范名（due、done……）→ 卡上的属性名。不写的用设置 `[view.fields]`。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
    /// 表格显示哪些列；不写就是结果里出现的全部。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
}

impl View {
    /// AI 每轮读的一行概要：标题、画法、几张卡。
    pub fn summary(&self, cards: usize) -> String {
        format!("「{}」{} {cards} 张卡", self.title, self.show.key())
    }
}

/// 视图出的一行：一张卡。`props` 先是规范字段（due、done……，值取自卡上对应名字的属性，缺就不在），再是列。
/// 画法只认规范名，用户把 due 叫成 deadline 也不影响画法。
#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub id: Id,
    pub title: String,
    pub props: Vec<(String, Value)>,
}
