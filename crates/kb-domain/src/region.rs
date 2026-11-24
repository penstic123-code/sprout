//! 区域：全局空间里的一块，一块白板就是一个区域（plan.md 3.4）。

use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Region {
    pub id: Id,
    pub name: String,
    /// 边界 [x0, y0, x1, y1]，世界坐标。
    pub bounds: [f64; 4],
    /// 样式覆盖：同 Instance::style。
    pub style: Option<String>,
}
