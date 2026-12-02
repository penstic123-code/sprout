//! [ui.chat_width]：聊天面板能拖到多宽（逻辑像素）和内边缘那条能抓的缝有多粗。
//! 面板自己的样子是 [ui.chat]（普通部件）；默认宽是它的 size[0]，用户拖过的宽存在知识库设置 `[chat] width`。

use serde::Deserialize;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChatWidth {
    /// 最窄、最宽。
    pub min: f32,
    pub max: f32,
    /// 白板露出来那块至少多宽：面板最宽 = min(max, 窗口宽 - 左边空 - 它)，但不窄过 min。
    pub board_min: f32,
    /// 内边缘两侧各多宽的缝可以抓（鼠标变成左右箭头）。
    pub grip: f32,
    /// 拖到比最窄再窄这么多（逻辑像素），松手就收起。
    pub fold: f32,
    /// 双击边回默认宽：两下最多隔多少秒。
    pub double_secs: f32,
    /// 按下到松手指针挪过这么多（逻辑像素）就是拖，不算双击里的一下。
    pub slop: f32,
}
