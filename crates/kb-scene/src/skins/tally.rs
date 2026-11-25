//! 待办卡右上角的清单进度"做完 / 全部"（元信息字样 tag，宋体小字），和标题同一行顶对齐。
//! 只在有清单、卡片级（正文显示时）画；不占内容区（标题短，进度只有几个字宽）。

use kb_theme::NodeStyle;

use super::{Decoration, Geo, Info};
use crate::{draw::Align, measure, painter::Painter, slots::shown};

pub struct Tally;

impl Decoration for Tally {
    fn over(&self, p: &mut Painter, b: &Geo, s: &NodeStyle, info: &Info) {
        let items = &info.content.items;
        if items.is_empty() || !shown(&s.body) {
            return;
        }
        let done = items.iter().filter(|(_, d)| *d).count();
        let text = format!("{done}/{}", items.len());
        let w = measure::width(&text, s.tag.size) * b.k;
        // 和标题第一行的中线对齐：标题行高和元信息行高的差的一半。
        let dy = (s.title.size * s.title.line_height - s.tag.size * s.tag.line_height) * b.k / 2.0;
        p.text(&text, &s.tag, b.rect[2] - b.pad - w, b.rect[1] + b.pad + dy, w + s.tag.size * b.k, Align::Start, 1.0);
    }
}
