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
}
