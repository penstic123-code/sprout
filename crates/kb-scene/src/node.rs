//! 一个节点：当前样式（已经过渡好的）+ 皮肤 + 内容 → 图元。点、标签、卡片都走这同一段代码，
//! 区别全在样式数值里（尺寸、圆角、band 从 0 长出来……），所以级别之间的过渡就是原地的数值变化（design/visual.md）。
//! 主体永远是标准圆角矩形（圆角超过短边一半就是胶囊或圆），装饰在上面加东西。和实验室 lab/archive/old-canvas/node.js 一一对应。

use kb_theme::{Align as SkinAlign, Doodles, NodeStyle, Part, Pencil, Skin, TextStyle, WaveRule};

use crate::{
    content::Content,
    draw::{Prim, Rect},
    painter::{Painter, text_color},
    path, sheet,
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
    /// 功能的显示名：卡上不写功能名（visual-language.md 总则 7），只有录音卡的元信息行"录音 · 03:12"用它（skins/wave.rs）。
    pub kind_name: &'a str,
    /// 录音卡的波形和播放进度（别的卡是空的）。
    pub sound: skins::Sound<'a>,
    pub font: &'a str,
    pub font_mono: &'a str,
    pub pencil: &'a Pencil,
    pub doodles: &'a Doodles,
    /// 屏上圆角小于它（物理像素）按圆弧画（Painter::corner_min）。
    pub corner_min: f32,
    /// 主题 [wave]（录音卡的波形）。
    pub wave: &'a WaveRule,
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

impl NodeView<'_> {
    /// 尺寸单位 → 屏幕像素：fixed = 1 时不随白板缩放，fixed = 0 时跟着缩放。
    fn unit(&self) -> f32 {
        unit(self.style, self.zoom, self.dpr)
    }

    /// 节点在屏幕上占的矩形（含上浮、含装饰让出的地方）。
    pub fn rect(&self) -> Rect {
        rect(self.style, self.center, self.zoom, self.dpr)
    }

    /// 编辑框要盖住的两块：标题行和正文区（屏幕像素）。皮肤没有标题槽（自由文字 bare）时标题行是零高、正文从内边距起，
    /// 输入框正好盖在画出来的字上。
    pub fn edit_box(&self) -> EditBox {
        let s = self.style;
        let k = self.unit() * s.scale;
        let r = self.rect();
        let titled = self.skin.slots.contains(&Part::Title);
        let line = |t: &TextStyle| if titled { t.size * t.line_height } else { 0.0 };
        let free = (s.size[1] - line(&s.title)) / 2.0;
        let title_y = if self.skin.align == SkinAlign::Center && titled { free } else { s.padding.min(free) };
        let body_y = if titled { title_y + line(&s.title) + s.padding } else { title_y };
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

    /// 主体的几何和装饰（画和页脚"⋯"的命中框共用）。
    fn geometry(&self, s: &NodeStyle, k: f32) -> (Geo, Vec<&'static dyn skins::Decoration>) {
        let outer = self.rect();
        let mut b = Geo { w: outer[2] - outer[0], h: outer[3] - outer[1], k, pad: s.padding * k, band: (s.band * k).max(0.0), rect: outer, r: 0.0 };
        let decors: Vec<&dyn skins::Decoration> = self.skin.decor.iter().copied().map(skins::of).collect();
        for d in &decors {
            b.rect = d.rect(b.rect, &b);
        }
        b.r = sheet::radius(s, k, b.rect);
        (b, decors)
    }

    /// 页脚"⋯"的命中框（屏幕像素）：这张卡没画页脚或页脚里没有"⋯"时是 None。排法在 slots.rs 一份。
    pub fn more_rect(&self) -> Option<Rect> {
        let (s, k) = (self.style, self.unit() * self.style.scale);
        let (b, decors) = self.geometry(s, k);
        let inset = slots::inset(b.r);
        let paper = [b.rect[0] + inset, b.rect[1] + inset, b.rect[2] - inset, b.rect[3] - inset];
        let info = Info { content: self.content, doodles: self.doodles, kind: self.kind_name, sound: self.sound, wave: self.wave };
        let claimed: Vec<Part> = decors.iter().flat_map(|d| d.claims(&b, s, &info).iter().copied()).collect();
        slots::more_rect(s, self.skin, self.content, paper, &claimed, k)
    }

    /// 画出来。
    pub fn paint(&self, out: &mut Vec<Prim>) {
        let k = self.unit() * self.style.scale;
        // 窄卡标题降一档（ui-redesign.md「白板编辑规矩」改大小）：卡宽按样式单位比，换的只是这一回画的字号。
        let mut narrow = *self.style;
        if narrow.narrow[0] > 0.0 && narrow.size[0] < narrow.narrow[0] {
            narrow.title.size = narrow.narrow[1];
        }
        let s = &narrow;
        let (b, decors) = self.geometry(s, k);
        let [x0, y0, x1, y1] = b.rect;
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
            corner_min: self.corner_min,
            dry: false,
        };
        let info = Info { content: self.content, doodles: self.doodles, kind: self.kind_name, sound: self.sound, wave: self.wave };
        // 背卡、闪卡露出的那张卡边、标题页签垫在纸下面；纸（影、面、棱、纸边）和远看的纸、纸叠同一处画（sheet.rs）；栏目条、行号槽压在纸上。
        decors.iter().for_each(|d| d.under(&mut p, &b, s));
        let [down, inset] = s.peek.map(|v| v * k);
        if self.content.flashcard && down > 0.0 {
            sheet::paint(&mut p, [x0 + inset, y0 + down, x1 - inset, y1 + down], s, s.fill);
        }
        tab(&mut p, s, b.rect, k);
        sheet::paint(&mut p, b.rect, s, s.fill);
        decors.iter().for_each(|d| d.inside(&mut p, &b, s, &info));
        // 边框（细线 / 粗线、草稿的虚线）往卡里收半个线宽：不改卡的尺寸（ui-redesign.md 边框）。
        let w = s.stroke.width * k;
        if w > 0.0 {
            let h = w / 2.0;
            p.line(&path::round_rect(x0 + h, y0 + h, x1 - h, y1 - h, (b.r - h).max(0.0)), s.stroke.color, w, s.stroke.dash.0, 0);
        }
        decors.iter().for_each(|d| d.over(&mut p, &b, s, &info));
        // 选中框：离纸边一圈墨线，圆角和角形跟着这张纸（marks.rs，ui-redesign.md「白板编辑规矩」选中框）；平时透明，不画。
        let corner = sheet::corner(s.corner, b.r, b.rect, self.corner_min);
        crate::marks::outline(&mut *p.out, b.rect, b.r, corner, &s.outline, self.content.locked, self.doodles, self.dpr, s.opacity);
        if self.editing {
            return;
        }
        let inset = slots::inset(b.r);
        let mut area = [x0 + inset, y0 + inset, x1 - inset, y1 - inset];
        let paper = area;
        for d in &decors {
            area = d.area(area, &b, s, &info);
        }
        let claimed: Vec<Part> = decors.iter().flat_map(|d| d.claims(&b, s, &info).iter().copied()).collect();
        let card = slots::Card { rect: b.rect, shape: [b.r, sheet::corner(s.corner, b.r, b.rect, self.corner_min)] };
        slots::layout(&mut p, s, self.skin, self.content, paper, area, &claimed, &card);
    }
}

/// 标题页签（[heading.tab]）：卡顶探出一枚区域色签，离卡左边 tab_x；签的下半截压在纸下（先画签再画纸），只露出 tab[1] 高，顶上是圆的。
fn tab(p: &mut Painter, s: &NodeStyle, rect: Rect, k: f32) {
    let ([w, h], x) = (s.hl.tab.map(|v| v * k), rect[0] + s.hl.tab_x * k);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let color = p.fade(s.hl.color);
    p.out.push(Prim::Fill { rect: [x, rect[1] - h, x + w, rect[1] + h], radius: h, corner: 1.0, color });
}
