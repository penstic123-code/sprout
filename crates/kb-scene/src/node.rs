//! 一个节点：当前样式（已经过渡好的）+ 皮肤 + 内容 → 图元。点、标签、卡片都走这同一段代码，
//! 区别全在样式数值里（尺寸、圆角、band 从 0 长出来……），所以级别之间的过渡就是原地的数值变化（design/visual.md）。
//! 主体永远是标准圆角矩形（圆角超过短边一半就是胶囊或圆），装饰在上面加东西。和实验室 lab/node.js 一一对应。

use kb_theme::{Align as SkinAlign, Decor, Doodles, Journal, NodeStyle, Part, Pencil, Skin, TextStyle};

use crate::{
    content::Content,
    draw::{Prim, Rect},
    painter::{Painter, text_color},
    path,
    skins::{self, Geo, Info},
    slots,
    ui::{EditBox, Slot},
};

pub struct NodeView<'a> {
    pub style: &'a NodeStyle,
    pub skin: &'a Skin,
    /// 中心，屏幕像素。
    pub center: [f32; 2],
    pub zoom: f32,
    pub dpr: f32,
    pub content: &'a Content,
    /// 功能的显示名（类型标签、票根）。
    pub kind_name: &'a str,
    pub font: &'a str,
    pub font_mono: &'a str,
    pub pencil: &'a Pencil,
    pub doodles: &'a Doodles,
    /// 手账件（回形针）的样子。
    pub journal: &'a Journal,
    /// 套色错位（屏幕像素）。
    pub misregister: [f32; 2],
    pub seed: u64,
    /// 正在编辑：文字交给输入框画，这里不画。
    pub editing: bool,
}

fn unit(s: &NodeStyle, zoom: f32, dpr: f32) -> f32 {
    (zoom + (1.0 - zoom) * s.fixed) * dpr
}

/// 样式 s 的节点中心在 center（屏幕像素）时占的矩形。视口裁剪对屏外的实例只算这个，不建 NodeView。
pub fn rect(s: &NodeStyle, center: [f32; 2], zoom: f32, dpr: f32) -> Rect {
    let u = unit(s, zoom, dpr);
    let k = u * s.scale;
    let [w, h] = [s.size[0] * k, s.size[1] * k];
    let [cx, cy] = center;
    let cy = cy - s.lift * u;
    [cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0]
}

/// 中心到矩形最远处的距离（屏幕像素）：视口裁剪按它把查询框往外放。
pub fn reach(s: &NodeStyle, zoom: f32, dpr: f32) -> f32 {
    let r = rect(s, [0.0, 0.0], zoom, dpr);
    r.iter().fold(0.0, |m, v| m.max(v.abs()))
}

impl NodeView<'_> {
    /// 尺寸单位 → 屏幕像素：fixed = 1 时不随白板缩放，fixed = 0 时跟着缩放。
    fn unit(&self) -> f32 {
        unit(self.style, self.zoom, self.dpr)
    }

    /// 节点在屏幕上占的矩形（含上浮、含装饰让出的地方）。
    pub fn rect(&self) -> Rect {
        rect(self.style, self.center, self.zoom, self.dpr)
    }

    /// 编辑框要盖住的两块：标题行和正文区（屏幕像素）。
    pub fn edit_box(&self) -> EditBox {
        let s = self.style;
        let k = self.unit() * s.scale;
        let r = self.rect();
        let line = |t: &TextStyle| t.size * t.line_height;
        let free = (s.size[1] - line(&s.title)) / 2.0;
        let title_y = if self.skin.align == SkinAlign::Center { free } else { s.padding.min(free) };
        let body_y = title_y + line(&s.title) + s.padding;
        let (x0, x1) = (r[0] + s.padding * k, r[2] - s.padding * k);
        let color = |t: &TextStyle| {
            let [r, g, b, a] = text_color(t).0;
            [r, g, b, a * s.opacity]
        };
        EditBox {
            card: r,
            title: Slot { rect: [x0, r[1] + title_y * k, x1, r[1] + (title_y + line(&s.title)) * k], size: s.title.size * k, color: color(&s.title) },
            body: Slot { rect: [x0, r[1] + body_y * k, x1, r[3] - s.padding * k], size: s.body.size * k, color: color(&s.body) },
        }
    }

    /// 画出来；整张卡歪着贴（样式 tilt）时，这一张的图元（连投影）包进一对 Turn/Unturn，渲染时整组一次转好。
    /// 命中检测仍用没转的矩形：歪 1.2° 时角上最多差约 3 个单位，落在影子里，点不偏。
    pub fn paint(&self, out: &mut Vec<Prim>) {
        let tilt = self.style.tilt;
        if tilt == 0.0 {
            return self.paint_upright(out);
        }
        // 角度按卡片 id 散在 ±tilt 之间（九档），缩放拖动时不变；张张一样歪反而像排过版。
        // 先乘一个奇数再取高位，相邻 id 也能落到不同档。
        let step = (self.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 60) % 9;
        let spread = step as f32 / 4.0 - 1.0;
        let [x0, y0, x1, y1] = self.rect();
        out.push(Prim::Turn { center: [(x0 + x1) / 2.0, (y0 + y1) / 2.0], angle: (tilt * spread).to_radians() });
        self.paint_upright(out);
        out.push(Prim::Unturn);
    }

    fn paint_upright(&self, out: &mut Vec<Prim>) {
        let s = self.style;
        let (u, k) = (self.unit(), self.unit() * s.scale);
        let outer = self.rect();
        let mut b = Geo { w: outer[2] - outer[0], h: outer[3] - outer[1], k, pad: s.padding * k, band: (s.band * k).max(0.0), rect: outer, r: 0.0 };
        // 回形针每种皮肤都带：由内容认出来（带链接）才画，主题 [journal] 里 doodle 写空就整个关掉。
        const ALWAYS: [Decor; 1] = [Decor::Clip];
        let decors: Vec<&dyn skins::Decoration> =
            ALWAYS.into_iter().chain(self.skin.decor.iter().copied().filter(|d| !ALWAYS.contains(d))).map(skins::of).collect();
        for d in &decors {
            b.rect = d.rect(b.rect, &b);
        }
        let [x0, y0, x1, y1] = b.rect;
        b.r = (s.radius * k).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let b = b;
        let body = path::round_rect(x0, y0, x1, y1, b.r);

        // 环境影在下、接触影在上：纸贴着桌面，不浮。
        for sh in [&s.shadow2, &s.shadow].into_iter().filter(|sh| sh.color.0[3] > 0.0) {
            let [r, g, bl, a] = sh.color.0;
            let dy = sh.dy * u;
            out.push(Prim::Shadow { rect: [x0, y0 + dy, x1, y1 + dy], radius: b.r, blur: sh.blur * u, color: [r, g, bl, a * s.opacity] });
        }
        let mut p = Painter {
            out,
            k,
            dpr: self.dpr,
            pencil: self.pencil,
            seed: self.seed,
            opacity: s.opacity,
            anchor: self.center,
            font: self.font,
            font_mono: self.font_mono,
            doodles: self.doodles,
            dry: false,
        };
        let info = Info { content: self.content, kind_name: self.kind_name, journal: self.journal };
        decors.iter().for_each(|d| d.under(&mut p, &b, s));
        p.fill(&body, s.fill, s.fill_mode, self.misregister);
        // 纸纹压在底色上、内容下：纸本身的纤维和明暗不匀，字和画都在它上面。
        p.grain(&body, s.grain);
        decors.iter().for_each(|d| d.inside(&mut p, &b, s, &info));
        if s.edge.width > 0.0 {
            p.line(&body, s.edge.color, s.edge.width * k, s.stroke.dash.0, 0);
        }
        if s.stroke.width > 0.0 {
            p.line(&body, s.stroke.color, s.stroke.width * k, s.stroke.dash.0, 0);
        }
        decors.iter().for_each(|d| d.over(&mut p, &b, s, &info));
        // 选中：四角外的裁切线（印刷品的裁切标记），每角两笔，离纸角空三倍线宽；平时长为 0，不画。
        let [len, w] = s.mark.size.map(|v| v * k);
        if len > 0.0 && w > 0.0 {
            let g = w * 3.0;
            let bar = |a: f32, b: f32, c: f32, d: f32| path::rect([a.min(c), b.min(d), a.max(c), b.max(d)], 0.0);
            for (cx, cy, sx, sy) in [(x0, y0, -1.0, -1.0), (x1, y0, 1.0, -1.0), (x0, y1, -1.0, 1.0), (x1, y1, 1.0, 1.0)] {
                let (ax, ay) = (cx + sx * g, cy + sy * g);
                p.fill(&bar(ax, ay, ax + sx * len, ay + sy * w), s.mark.color, kb_theme::FillMode::Solid, [0.0, 0.0]);
                p.fill(&bar(ax, ay, ax + sx * w, ay + sy * len), s.mark.color, kb_theme::FillMode::Solid, [0.0, 0.0]);
            }
        }
        if self.editing {
            return;
        }
        // 圆角会吃掉角上的空间：内容区按圆角的 29%（1 - 1/√2）往里缩，圆和胶囊里的字也不会出界。
        let inset = b.r * 0.29;
        let mut area = [x0 + inset, y0 + inset, x1 - inset, y1 - inset];
        for d in &decors {
            area = d.area(area, &b);
        }
        let claimed: Vec<Part> = decors.iter().flat_map(|d| d.claims(&b).iter().copied()).collect();
        slots::layout(&mut p, s, self.skin, self.content, self.kind_name, area, &claimed);
    }
}
