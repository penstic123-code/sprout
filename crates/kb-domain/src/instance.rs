//! 视觉实例：一个节点在白板上的一次出现（plan.md 3.3 `instance` 表）。
//! 同一个节点可以在多个区域各有一个实例。

use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Instance {
    pub id: Id,
    pub node: Id,
    pub region: Id,
    /// 空间父级（树）。
    pub parent: Option<Id>,
    /// 中心点，世界坐标（100% 缩放下的逻辑像素）。用中心而不是左上角：点变卡片时原地长大。
    pub pos: [f64; 2],
    /// 自定尺寸；None 用主题里的。
    pub size: Option<[f64; 2]>,
    /// 样式覆盖：主题 StylePatch 的 TOML 文本，由 kb-theme 解析（domain 不认识主题）。
    pub style: Option<String>,
    /// 留白档（design/canvas-objects.md「框的样式和背景」）：框里内容到边的距离，命令设置 `[space] pads` 的下标；None = 标准。
    /// 它改框的大小，是几何（kb-layout space.rs 现算），所以不放在样式覆盖里——命令层和几何都看不到主题。只对框有用。
    pub pad: Option<u8>,
    /// 层次（design/map.md R5、第 11 节）：大的盖在小的上面，空 = 0；同值按 id。拿起一张卡置顶、"放到最底下"写它。
    /// 老操作日志没有这个字段，空时也不写，所以老库、老日志照读。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<f64>,
}

impl Instance {
    /// 画序、点中序用的键：（z，id），从小到大 = 从下到上。
    pub fn layer(&self) -> (f64, Id) {
        (self.z.unwrap_or(0.0), self.id)
    }
}

/// 两个（z，id）谁在上：z 先比，同 z 按 id。实例和组件共用这一个比法（地图的 R5 只有一条规矩）。
pub fn layer_cmp(a: (f64, Id), b: (f64, Id)) -> std::cmp::Ordering {
    a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
}
