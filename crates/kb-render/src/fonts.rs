//! 程序自带的字体：编进程序，注册到 parley 的字体库里，主题里按名字（"PB Hand"）就能用。
//! 为什么自带：标题的手写感不能指望用户电脑上装了什么字体；正文仍用系统字体（雅黑），
//! 主题的字体列表里写在后面的会按字补缺（自带字体只裁了常用字，见 scripts/subset-font.py）。
//! 字体和许可证在 assets/fonts/，选型见 docs/design/visual-language.md。

use std::sync::Arc;

use parley::{FontContext, fontique::Blob};

const FONTS: &[&[u8]] = &[include_bytes!("../../../assets/fonts/pb-hand.ttf")];

/// 一个带自带字体的字体上下文。画字和量字各有一个，两边注册同一批字体，量的和画的才一致。
pub fn context() -> FontContext {
    let mut fonts = FontContext::default();
    for data in FONTS {
        fonts.collection.register_fonts(Blob::new(Arc::new(*data)), None);
    }
    fonts
}
