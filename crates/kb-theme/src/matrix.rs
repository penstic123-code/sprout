//! 四象限的字：轴两头的四个词和它们比普通小字大几成（kb-scene components/view/matrix.rs）。

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MatrixRule {
    /// 轴两头的字：左、右、上、下。
    pub axes: [String; 4],
    /// 轴头字相对节点小字（tag）的字号倍数。
    pub axis_scale: f32,
}
