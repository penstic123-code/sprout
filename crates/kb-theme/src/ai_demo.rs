//! [ai_demo]：AI 演示板画面上的数（design/ai-demo.md「镜头跟随」「指点」，样张 lab/ai-demo.html 的 --ai-*）。
//! 板的纸样在 [frame.look.ai_demo]；板里格子怎么排是命令设置 [ai_demo]（摆放由命令层写，读不到主题）。

use serde::Deserialize;

use crate::Rgba;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AiDemoLook {
    /// 聊天里演示板小条左边的竖条色。
    pub strip: Rgba,
    /// 正在讲的那张卡外面一圈淡紫光：颜色、离纸边多宽（屏上逻辑像素，远近一样）。
    pub ring: Rgba,
    pub ring_width: f32,
    /// 新卡从上方落下：起点在落点上方多高（屏上逻辑像素）。快慢和缓动是 [motion] ai_drop（挪卡是 ai_move）；省动效设置下直接出现。
    pub drop: f32,
    /// 开板时演示板占白板可见区的多大比例（镜头跟随：之后只在卡出了可见区时平移，不缩放）。
    pub fill: f32,
}
