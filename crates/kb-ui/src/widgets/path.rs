//! 路径（沉浸页纸外左上，design/ui-redesign.md「编辑页规矩」）：几段名字从左往右，段间一枚小箭头，最后一段字深一档；
//! 前面可以带一个色点（收集盒的纸：黄点）。不可点、不登记命中：只是告诉人纸是从哪儿来的。
//! 外观取部件 page_path（字、箭头：size[0] 是箭头图标的大小、size[1] 是行高，padding 是箭头两边的空，stroke 是箭头的线）、
//! page_path_current（最后一段的字）、page_path_dot（点：size 点径，padding 点到字的空）。

use kb_scene::draw::{Align, Prim};

use crate::{Icon, measure::Measure, paint::{fade, font_of}, ui::Ui};

impl Ui<'_> {
    /// at：这一行的左边和竖直中线（物理像素）；dot：前面画一个色点；m 量字宽。返回画到哪儿（右边的 x）。
    pub fn path(&mut self, at: [f32; 2], names: &[&str], dot: bool, m: &mut dyn Measure) -> f32 {
        let d = self.dpr;
        let (s, cur, pt) = (self.look("page_path", 0), self.look("page_path_current", 0), self.look("page_path_dot", 0));
        let [x0, mid] = at;
        let h = s.size[1] * d;
        let mut x = x0;
        if dot {
            let r = pt.size[0] * d / 2.0;
            self.sink().push(Prim::Fill { rect: [x, mid - r, x + 2.0 * r, mid + r], radius: r, corner: 1.0, color: pt.fill.0 });
            x += 2.0 * r + pt.padding * d;
        }
        let last = names.len().saturating_sub(1);
        for (i, name) in names.iter().enumerate() {
            if i > 0 {
                // 箭头图标框 size[0]，两边各空 padding；线宽、颜色取 page_path 的 stroke。
                let (w, gap) = (s.size[0] * d, s.padding * d);
                self.draw_icon_as(Icon::ChevronRight, [x + gap, mid - w / 2.0, x + gap + w, mid + w / 2.0], fade(s.stroke.color.0, s.opacity), "page_path");
                x += w + 2.0 * gap;
            }
            let t = if i == last { &cur.title } else { &s.title };
            let w = m.width(name, font_of(t, &self.theme.global.font), t.size, t.weight, t.tracking) * d;
            // 右边多给一个箭头空，量和画的舍入差不至于把最后一个字截掉。
            self.draw_text([x, mid - h / 2.0, x + w + s.padding * d, mid + h / 2.0], 0.0, name, t, 1.0, Align::Start);
            x += w;
        }
        x
    }
}
