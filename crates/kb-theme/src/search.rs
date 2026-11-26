//! [ui.search_at]：搜索面板摆在哪。面板、输入行、行的样子是普通部件（[ui.search*]）；离窗口顶是窗口高的几分之几，
//! 不是一个固定像素，所以不放在部件的 padding 里。

use serde::Deserialize;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchAt {
    /// 面板上沿离窗口顶 = 窗口高 × top（样张 12vh）。
    pub top: f32,
}
