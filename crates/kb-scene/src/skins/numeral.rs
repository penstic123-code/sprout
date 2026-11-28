//! 角标装饰标记：右上角勾选徽章由 `[skin.todo] mark`（`[deco.check]` 贴纸，与灯泡同尺同位）绘制，
//! 这里保留 `Decor::Numeral` 枚举用于浮条缩略图标识别，不再在右上角叠写文字数字。

use kb_theme::NodeStyle;

use super::{Decoration, Geo, Info};
use crate::painter::Painter;

pub struct Numeral;

impl Decoration for Numeral {
    fn over(&self, _: &mut Painter, _: &Geo, _: &NodeStyle, _: &Info) {}
}
