//! 待办卡右上角的大数字（visual-language.md「纸卡片」）：做完的数用宋体 600、字号 band、红（accent）——这张卡唯一的红；
//! 后面跟"/ 全部"（第二档字 minor，墨色）。两段底边对齐，整组右边压在右内边距线上，底边和标题第一行的底边齐平。
//! 只在有清单、卡片级（正文显示时）画；不占内容区（标题短，大数字只有两三个字宽）。

use kb_theme::{NodeStyle, TextStyle};

use super::{Decoration, Geo, Info};
use crate::{draw::Align, measure, painter::Painter, slots::shown};

pub struct Numeral;

impl Decoration for Numeral {
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, info: &Info) {
        let items = &info.content.items;
        if items.is_empty() || !shown(&s.body) || b.band < 1.0 {
            return;
        }
        let done = items.iter().filter(|(_, d)| *d).count().to_string();
        let tail = format!(" / {}", items.len());
        // 行高 1：两段的字框就是字号那么高，底边对齐就近似是基线对齐（差的只是两种字号的下伸部分）。
        let small = TextStyle { line_height: 1.0, ..s.minor };
        let big = TextStyle { size: b.band / b.k, color: s.accent, line_height: 1.0, ..s.minor };
        let (dw, tw) = (measure::width(&done, big.size, big.tracking) * b.k, measure::width(&tail, small.size, small.tracking) * b.k);
        let bottom = b.rect[1] + b.pad + s.title.size * s.title.line_height * b.k;
        let right = b.rect[2] - b.pad;
        p.text(&tail, &small, right - tw, bottom - small.size * b.k, tw + small.size * b.k, Align::Start, 1.0);
        p.text(&done, &big, right - tw - dw, bottom - b.band, dw + big.size * b.k, Align::Start, 1.0);
    }
}
