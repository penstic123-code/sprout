//! 关系线（[edge]）、树的版面和树角色。

use std::collections::HashMap;
use serde::Deserialize;
use crate::{NodePatch, Rgba};
use super::*;

/// 一种关系的连线。宽度、箭头、虚线都是屏幕像素。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeStyle {
    pub color: Rgba,
    pub width: f32,
    /// 终点箭头两翼的长度（屏幕像素），0 不画。
    pub arrow: f32,
    /// 两端实心圆点的半径（屏幕像素），0 不画。
    #[serde(default)]
    pub dot: f32,
    /// 虚线 [实, 空]；不写是实线。
    #[serde(default)]
    pub dash: [f32; 2],
    /// 连线预算里的排序权重：越大越先画（同为"和选中无关、没确认"时比它）。
    #[serde(default = "one")]
    pub weight: f32,
}

pub(super) fn one() -> f32 {
    1.0
}

/// [layout]：布局算法用的尺度（世界单位）。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutRule {
    /// 两张相邻的卡之间想要的距离：力导向的理想边长、聚焦一圈的间距。
    pub spacing: f64,
    /// 树形摆放（演示库）相邻两格的步长 [横, 竖]：横向要让标签级（屏幕像素固定）的胶囊在最小缩放下也不相碰。
    pub tree: [f64; 2],
}

/// [tree]：树的配色（design/visual.md「树的配色」）。每个顶层分支按顺序取一个色板，后代继承；
/// 中心主题 / 分支 / 后代各一层差异，盖在区域覆盖之后、实例覆盖之前。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeRule {
    pub tints: Vec<String>,
    pub root: TreeRole,
    pub branch: TreeRole,
    pub leaf: TreeRole,
}

/// 一种位置在两级上各自的差异（只换色板时什么都不用写）。
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TreeRole {
    pub label: NodePatch,
    pub card: NodePatch,
}

impl TreeRole {
    pub fn get(&self, lod: Lod) -> &NodePatch {
        match lod {
            Lod::Label => &self.label,
            Lod::Card => &self.card,
        }
    }
}

/// [edge]：预算、聚合线，和每种关系一段 [edge.<名>]。
/// 语义关系先找 [edge.<关系类型>]（supports、contradicts……），没有再用 [edge.semantic]。
#[derive(Clone, Debug, Deserialize)]
pub struct Edges {
    /// 屏幕上同时画的连线上限；超出的聚合成带计数的粗线。
    pub budget: f32,
    /// 鼠标离建议线多近（屏幕像素）算悬停在线上，出确认 / 拒绝按钮。
    pub hover: f32,
    /// R7 悬停延迟（秒）：指针停在卡或区域上满这么久才激活悬停关系，扫过不闪。
    pub hover_delay: f32,
    /// R7 选中或激活悬停对象时，无关连线的透明度系数。
    pub dim_alpha: f32,
    /// R7 屏外关系的边缘短线长度（逻辑像素）。
    pub edge_stub: f32,
    /// R7 屏外短线终点与去处签离视口边的留白（逻辑像素）。
    pub edge_margin: f32,
    /// 折线拐角的圆角半径、没有后台走法时拐弯处离终点多远（世界单位，跟着缩放）。
    pub corner: f32,
    pub stub: f32,
    /// 直角线绕开同空间别的纸（kb-scene channel.rs，局部单位）：离纸边空多少、每拐一次弯折合多长、同一段空隙里几条线并排的间距；
    /// 一条线的范围里多过 crowd 张纸就不绕（后台算不起），直连压在纸下。
    pub clear: f32,
    pub turn: f32,
    pub lane: f32,
    pub crowd: f32,
    /// 线上的批注（小号宋体，画在线的中点，底下垫一块桌面色盖住线）：字体、字号（世界单位，跟着缩放）、字重、行高、颜色；
    /// 折算到屏幕上小于 note_min（屏幕像素）就不画；最宽 note_width、衬底四周多出的边是行高多出的那半。
    pub note_font: String,
    pub note_size: f32,
    pub note_weight: f32,
    pub note_line: f32,
    pub note_color: Rgba,
    pub note_min: f32,
    pub note_width: f32,
    /// 连接点（悬停的卡四边中点的小墨点）：半径（屏幕像素）、颜色、鼠标离它多近算按在上面（屏幕像素）。
    pub anchor_radius: f32,
    pub anchor_color: Rgba,
    pub anchor_hit: f32,
    /// 弯线的把手（design/line-bend.md）：鼠标靠近线中点时出的小墨点，半径（屏幕像素）、颜色、鼠标离它多近算按在上面（屏幕像素）。
    pub handle_radius: f32,
    pub handle_color: Rgba,
    pub handle_hit: f32,
    /// 从连接点拖线时的预览线：连接点的颜色乘 ghost_alpha、线宽（屏幕像素）。
    pub ghost_alpha: f32,
    pub ghost_width: f32,
    pub bundle: Bundle,
    /// 远看（中间档、地图档）所有线换成的墨色和粗细（屏幕像素，不比近看粗）；合并线不按条数加深（kb-scene board/edges.rs）。
    pub far: FrameStroke,
    /// [edge.status.<名>]：关系状态（suggested……）盖在类型样式上的差异；confirmed 不用写。
    #[serde(default)]
    pub status: HashMap<String, EdgeStatus>,
    #[serde(flatten)]
    pub kinds: HashMap<String, EdgeStyle>,
}

/// 状态差异：颜色透明度乘上 alpha，虚线换成 dash（[0, 0] = 沿用类型的）。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EdgeStatus {
    pub alpha: f32,
    #[serde(default)]
    pub dash: [f32; 2],
}

impl Edges {
    /// kind 是四种关系的名字，sub 是语义关系的类型。
    pub fn style(&self, kind: &str, sub: Option<&str>) -> Option<&EdgeStyle> {
        sub.and_then(|s| self.kinds.get(s)).or_else(|| self.kinds.get(kind))
    }

    /// 类型样式再盖上状态（status 是 `RelationStatus::word`）。
    pub fn styled(&self, kind: &str, sub: Option<&str>, status: &str) -> Option<EdgeStyle> {
        let mut s = *self.style(kind, sub)?;
        if let Some(st) = self.status.get(status) {
            s.color.0[3] *= st.alpha;
            if st.dash[0] + st.dash[1] > 0.0 {
                s.dash = st.dash;
            }
        }
        Some(s)
    }
}
