//! 组件：白板上不是笔记的东西（进度、以后的关系白板）。数据放通用 `component` 表：kind + JSON（design/data.md 3.3），
//! 所以加一种组件不改表结构、不加 Change。`data` 是那种组件自己的 JSON 文本（domain 不依赖 serde_json），
//! 由认识这个 kind 的地方解析（进度见 progress.rs）。

use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Component {
    pub id: Id,
    pub kind: String,
    /// 放在哪块白板上。
    pub region: Id,
    /// 中心点，世界坐标（同 Instance::pos）。
    pub pos: [f64; 2],
    pub data: String,
}
