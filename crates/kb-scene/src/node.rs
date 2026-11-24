//! 一个节点：当前样式（已经过渡好的）→ 图元。点、标签、卡片都走这同一段代码，
//! 区别全在样式数值里，所以级别之间的过渡就是原地的数值变化（plan.md 5.3）。

use kb_theme::{NodeStyle, Part, Pencil, Skin, TextStyle};

use crate::{
    draw::{Align, Color, Prim, Rect, Text},
    ui::{EditBox, Slot},
    outline,
    pencil::Pen,
    shape, skins,
};

pub struct NodeView<'a> {
    pub style: &'a NodeStyle,
    pub skin: &'a Skin,
    /// 中心，屏幕像素。
    pub center: [f32; 2],
    pub zoom: f32,
    pub dpr: f32,
    pub title: &'a str,
    pub body: &'a str,
    pub tag: &'a str,
    pub font: &'a str,
    pub pencil: &'a Pencil,
    pub seed: u64,
    /// 正在编辑：文字交给输入框画，这里不画。
    pub editing: bool,
}

impl NodeView<'_> {
    /// 尺寸单位 → 屏幕像素：fixed = 1 时不随白板缩放，fixed = 0 时跟着缩放。
    fn unit(&self) -> f32 {
        (self.zoom + (1.0 - self.zoom) * self.style.fixed) * self.dpr
    }

    /// 节点在屏幕上占的矩形（含上浮）。
    pub fn rect(&self) -> Rect {
        let s = self.style;
        let (u, k) = (self.unit(), self.unit() * s.scale);
        let [w, h] = [s.size[0] * k, s.size[1] * k];
        let [cx, cy] = self.center;
        let cy = cy - s.lift * u;
        [cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0]
    }

    /// 标题、正文、标签的上沿（尺寸单位，相对卡片顶）。
    fn slot_tops(&self) -> (f32, f32, f32) {
        let s = self.style;
        let line = |t: &TextStyle| t.size * t.line_height;
        let free = (s.size[1] - line(&s.title)) / 2.0;
        let title_y = if shape::centered(self.skin.shape) { free } else { s.padding.min(free) };
        (title_y, title_y + line(&s.title) + s.padding, s.size[1] - s.padding - line(&s.tag))
    }

    /// 编辑框要盖住的两块：标题行和正文区（屏幕像素）。
    pub fn edit_box(&self) -> EditBox {
        let s = self.style;
        let k = self.unit() * s.scale;
        let r = self.rect();
        let (title_y, body_y, _) = self.slot_tops();
        let (x0, x1) = (r[0] + s.padding * k, r[2] - s.padding * k);
        let color = |t: &TextStyle| [t.color.0[0], t.color.0[1], t.color.0[2], t.color.0[3] * t.opacity * s.opacity];
        EditBox {
            card: r,
            title: Slot { rect: [x0, r[1] + title_y * k, x1, r[1] + (title_y + s.title.size * s.title.line_height) * k], size: s.title.size * k, color: color(&s.title) },
            body: Slot { rect: [x0, r[1] + body_y * k, x1, r[3] - s.padding * k], size: s.body.size * k, color: color(&s.body) },
        }
    }

    pub fn paint(&self, out: &mut Vec<Prim>) {
        let s = self.style;
        let (u, k) = (self.unit(), self.unit() * s.scale);
        let r = self.rect();
        let radius = s.radius * k;
        let fade = |c: Color| [c[0], c[1], c[2], c[3] * s.opacity];

        if s.shadow.color.0[3] > 0.0 {
            let dy = s.shadow.dy * u;
            let rect = [r[0], r[1] + dy, r[2], r[3] + dy];
            out.push(Prim::Shadow { rect, radius, blur: s.shadow.blur * u, color: fade(s.shadow.color.0) });
        }
        out.push(Prim::Fill { rect: r, radius, color: fade(s.fill.0) });
        self.outline(out, r, radius, k, fade(s.stroke.color.0));

        for deco in &self.skin.deco {
            skins::paint(out, *deco, s, r, k, &fade);
        }

        // 文字按尺寸单位排，左上角对齐到卡片里。
        let centered = shape::centered(self.skin.shape);
        let align = if centered { Align::Center } else { Align::Start };
        let (title_y, body_y, tag_y) = self.slot_tops();
        // 只画皮肤声明的内容槽；编辑中的卡片文字由输入框画。
        for part in self.skin.slots.iter().filter(|_| !self.editing) {
            let (text, style, y) = match part {
                Part::Title => (self.title, &s.title, title_y),
                Part::Body => (self.body, &s.body, body_y),
                Part::Tag => (self.tag, &s.tag, tag_y),
            };
            let color = fade([style.color.0[0], style.color.0[1], style.color.0[2], style.color.0[3] * style.opacity]);
            let max_lines = style.max_lines.round().max(0.0) as u32;
            if color[3] <= 0.0 || max_lines == 0 || text.is_empty() {
                continue;
            }
            let max_width = (s.size[0] - 2.0 * s.padding).max(0.0);
            out.push(Prim::Text(Text {
                text: visible(text, style, max_width, max_lines).to_string(),
                font: self.font.to_string(),
                origin: [r[0] + s.padding * k, r[1] + y * k],
                size: style.size,
                weight: style.weight,
                line_height: style.line_height,
                max_width,
                max_lines,
                align,
                color,
                scale: k,
            }));
        }
    }

    /// 边框：干净线条直接描边；否则铅笔笔触，尖角形状四条边各自出头。
    fn outline(&self, out: &mut Vec<Prim>, r: Rect, radius: f32, k: f32, color: Color) {
        let width = self.style.stroke.width * k;
        if width <= 0.0 || color[3] <= 0.0 {
            return;
        }
        let pc = self.pencil;
        if pc.is_clean() {
            out.push(Prim::Stroke { rect: r, radius, color, width });
            return;
        }
        let pen = Pen { pencil: pc, color, width, dpr: self.dpr, seed: self.seed };
        let step = pc.step * self.dpr;
        if shape::sharp(self.skin.shape) && pc.overshoot > 0.0 {
            for (i, side) in outline::sides(r, pc.overshoot * self.dpr, step, k).iter().enumerate() {
                Pen { seed: pen.seed ^ (i as u64 + 1), ..pen }.stroke(out, side, None);
            }
        } else {
            let (line, len) = outline::round_rect(r, radius, step, k);
            pen.stroke(out, &line, Some(len));
        }
    }
}

/// 最多能显示出来的那一段开头。没有哪个字形窄于四分之一字号，所以一行最多 max_width ÷ (字号/4) 个字；
/// 超出的部分一定看不见，不交给排版。级别过渡时字号每帧在变、排版缓存不命中，
/// 不截的话每帧要给每张卡片排整篇正文。
fn visible<'t>(text: &'t str, style: &TextStyle, max_width: f32, max_lines: u32) -> &'t str {
    let per_line = (max_width / (style.size / 4.0).max(f32::EPSILON)).ceil() as usize;
    let limit = per_line.saturating_mul(max_lines as usize);
    text.char_indices().nth(limit).map_or(text, |(i, _)| &text[..i])
}
