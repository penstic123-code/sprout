//! 手绘笔迹（roadmap P5 包 ③，design/data.md `stroke` 表）。点已经在 kb-scene 采样、平滑过，这里只存结果。
//! 两种：空间笔迹固定在世界坐标；语义笔迹（members 非空）圈住了几张卡，画的时候按成员当前位置重建轮廓。

use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Pen,
    Highlighter,
}

impl Tool {
    /// 主题 [stroke.<名>] 的键。
    pub fn key(self) -> &'static str {
        match self {
            Tool::Pen => "pen",
            Tool::Highlighter => "highlighter",
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Stroke {
    pub id: Id,
    pub region: Id,
    pub tool: Tool,
    /// [x, y, 压力 0–1]，世界坐标。
    pub points: Vec<[f64; 3]>,
    /// 圈住的实例 id（语义笔迹）。空 = 空间笔迹。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<Id>,
    /// 画下时成员中心的外接框 [x0, y0, x1, y1]：之后按成员当前的外接框把轮廓映射过去。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<[f64; 4]>,
}
