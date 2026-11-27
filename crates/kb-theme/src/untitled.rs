//! 标题显示的唯一规则（主人 2026-11-26）：标题是空的（新建的卡没写标题），哪里显示标题都写 `[global.untitled]` 的字、
//! 按它的透明度淡下去（灰）。字和淡多少是主题数据；各页只调 `Theme::shown_title`，不各自写"无标题"。
//! 用透明度而不是一个固定灰色：卡面有浅有深（便签黄、深色卡面），同一份字色淡下去在哪张纸上都是"灰的那行"。

use serde::Deserialize;

use crate::Theme;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Untitled {
    /// 空标题处显示的字。
    pub text: String,
    /// 乘到这行字原来的透明度上。
    pub opacity: f32,
}

impl Theme {
    /// 要显示的标题和它的透明度系数：有字原样、系数 1；空（全是空白也算）换成"无标题"、系数取主题。
    pub fn shown_title<'a>(&'a self, title: &'a str) -> (&'a str, f32) {
        let u = &self.global.untitled;
        if title.trim().is_empty() { (&u.text, u.opacity) } else { (title, 1.0) }
    }
}
