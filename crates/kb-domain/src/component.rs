//! 组件：白板上不是笔记的东西（进度、关系白板）。数据放通用 `component` 表：kind + JSON（design/data.md 3.3），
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
    /// 放在哪个空间（框的实例 id）；空 = 根空间，旧数据没有这个字段也读成根空间。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
    /// 中心点，所在空间的局部坐标（同 Instance::pos）。
    pub pos: [f64; 2],
    /// 宽、高（同 Instance::size）；没有 = 主题里这种组件的默认大小。旧数据没有这个字段。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 2]>,
    pub data: String,
    /// 层次（同 Instance::z，和卡排在同一个 (z, id) 序里）；旧数据没有这个字段 = 0，0 不写。
    #[serde(default, skip_serializing_if = "is_zero")]
    pub z: f64,
}

fn is_zero(z: &f64) -> bool {
    *z == 0.0
}

impl Component {
    pub fn layer(&self) -> (f64, Id) {
        (self.z, self.id)
    }
}
