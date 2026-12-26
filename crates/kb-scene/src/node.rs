//! 一个节点：当前样式（已经过渡好的）+ 皮肤 + 内容 → 图元。点、标签、卡片都走这同一段代码，
//! 区别全在样式数值里（尺寸、圆角、band 从 0 长出来……），所以级别之间的过渡就是原地的数值变化（design/visual.md）。
//! 主体永远是标准圆角矩形（圆角超过短边一半就是胶囊或圆），装饰在上面加东西。和实验室 lab/archive/old-canvas/node.js 一一对应。

use kb_theme::{NodeStyle, Part, Skin, TextStyle, Theme};

use crate::{
    card_ink,
    content::Content,
    decor,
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
    /// 字体、笔、小图标、圆弧阈值、波形规则都从它取。
    pub theme: &'a Theme,
    pub seed: u64,
    /// 正在编辑：文字交给输入框画，这里不画。
    pub editing: bool,
    /// 这张卡的图渲染器解不开（kb-render 报的）：图位画占位（slots.rs）。
    pub missing: bool,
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

    /// 纸的尺寸单位（样式单位 → 物理像素）：纸的矩形、装饰让出的内容区都按它量；远看的标题按它跟着纸缩放（glance.rs）。
    pub fn k(&self) -> f32 {
        self.unit() * self.style.scale
    }

    /// 节点在屏幕上占的矩形（含上浮、含装饰让出的地方）。
    pub fn rect(&self) -> Rect {
        rect(self.style, self.center, self.zoom, self.dpr)
    }

    /// 编辑框要盖住的两块：标题和正文（屏幕像素）。和画（`paint_near`）是同一次排版（slots::layout 记下的两槽），
    /// 只是字不出（不透明度 0）：输入框正好盖在画字的地方，收掉编辑卡面不变。色带拿走标题的卡，标题框在色带里（色带自己画标题的那一行）。
    pub fn edit_box(&self) -> EditBox {
        let k = self.k();
        // 输入框总按编辑样子排；卡面还在缓过来时框里的字先不出（透明），缓到了正好接上画的字。
        let s = &NodeStyle { typing: 1.0, ..self.narrowed() };
        let shown = if self.style.typing >= 1.0 { s.opacity } else { 0.0 };
        let mut scratch = Vec::new();
        let mut p = Painter::new(&mut scratch, self.theme, k, self.dpr, self.seed, 0.0, self.center);
        let info = self.info(0.0);
        let (b, decors) = self.geometry(s, k);
        let hits = self.lay(&mut p, s, &b, &decors, &info);
        let banded = decors.iter().any(|d| d.claims(&b, s, &info).contains(&Part::Title)) && b.band >= 1.0;
        let title = hits.title.or_else(|| {
            let lh = s.title.line(k);
            let ty = b.rect[1] + (b.band - lh) / 2.0;
            banded.then(|| [b.rect[0] + b.pad, ty, b.rect[2] - b.pad, ty + lh])
        });
        let slot = |rect: Rect, t: &TextStyle| {
            let [r, g, bl, a] = text_color(t).0;
            Slot { rect, size: t.size * k, line: t.line(k), tracking: t.tracking, weight: t.weight, color: [r, g, bl, a * shown] }
        };
        EditBox { card: self.rect(), title: title.map(|r| slot(r, &s.title)), body: hits.body.map(|r| slot(r, &s.body)) }
    }

    /// 主体的几何和装饰。
    fn geometry(&self, s: &NodeStyle, k: f32) -> (Geo, Vec<&'static dyn skins::Decoration>) {
        let outer = self.rect();
        let mut b = Geo { w: outer[2] - outer[0], h: outer[3] - outer[1], k, pad: s.padding * k, band: (s.band * k).max(0.0), rect: outer, r: 0.0 };
        let decors: Vec<&dyn skins::Decoration> = self.skin.decor.iter().copied().map(skins::of).collect();
        for d in &decors {
            b.rect = d.rect(b.rect, &b);
        }
        b.r = sheet::radius(s, k, b.rect);
        if self.skin.decor.contains(&kb_theme::Decor::Band) {
            b.band = skins::band_fit(&b, s, &self.content.title);
        }
        (b, decors)
    }

    /// 画出来；返回页脚里点得到的命中框（功能名、"⋯"，屏幕像素，排法和画同一份，slots.rs）：没画页脚或正在编辑（文字归输入框，页脚不画）时都是 None。
    pub fn paint(&self, out: &mut Vec<Prim>) -> slots::FootHits {
        self.paint_near(out, 1.0)
    }

    /// 画近看卡片并单独控制内部槽内容（文字、行内图、清单、分割线、页脚、卡上笔迹）的不透明度：
    /// 纸面与边框装饰保持完整不透明，供近看 ↔ 远看交叉淡化时平滑隐去全部近看内容（含图片），不闪烁。
    pub fn paint_near(&self, out: &mut Vec<Prim>, content_alpha: f32) -> slots::FootHits {
        let k = self.k();
        let s = &self.narrowed();
        let mut p = Painter::new(out, self.theme, k, self.dpr, self.seed, s.opacity, self.center);
        // 刚进编辑、卡面还在从平时样子缓向编辑样子（s.typing < 1）时字照画，缓到了才交给输入框；
        // 输入框接管文字期间仍照常跑 `lay`（跳过 `Prim::Text`），让标题荧光笔、下划线等装饰随打字实时呈现，收笔零闪烁。
        let typed = self.editing && s.typing >= 1.0;
        let info = self.info(if typed { 0.0 } else { content_alpha });
        let (b, decors) = self.geometry(s, k);
        self.draw_paper(&mut p, s, k, &info, &b, &decors, true);
        if content_alpha <= 0.0 {
            return slots::FootHits::default();
        }
        p.opacity = s.opacity * content_alpha;
        p.hide_text = typed;
        let hits = self.lay(&mut p, s, &b, &decors, &info);
        if typed { slots::FootHits::default() } else { hits }
    }

    /// 纸上的内容（slots::layout）、录音卡的播放钮和波形条、卡上笔迹：画和编辑框（`edit_box`）共用这一次排版。
    fn lay(&self, p: &mut Painter, s: &NodeStyle, b: &Geo, decors: &[&'static dyn skins::Decoration], info: &Info) -> slots::FootHits {
        let k = b.k;
        let [x0, y0, x1, y1] = b.rect;
        let inset = slots::inset(b.r);
        let mut area = [x0 + inset, y0 + inset, x1 - inset, y1 - inset];
        let paper = area;
        for d in decors {
            area = d.area(area, b, s, info);
        }
        let claimed: Vec<Part> = decors.iter().flat_map(|d| d.claims(b, s, info).iter().copied()).collect();
        let card = slots::Card { rect: b.rect, shape: [b.r, sheet::corner(s.corner, b.r, b.rect, self.theme.lod.corner * self.dpr)], missing: self.missing };
        let mut hits = slots::layout(p, s, self.skin, self.content, paper, area, &claimed, &card);
        if self.skin.decor.contains(&kb_theme::Decor::Wave) {
            hits.play = hits.play.or_else(|| skins::wave::play_rect(b, s));
            hits.wave = skins::wave::bar_rect(b, s);
        }
        // 编辑页上画的笔迹压在字上面；正文不显示的级别（远看）不画。
        if slots::shown(&s.body) {
            let unit = s.body.line(k) / self.theme.ui.page_text.body.line(1.0);
            card_ink::paint(p.out, self.theme, &self.content.ink, slots::text_box(s, area, k), &std::mem::take(&mut hits.rows), unit, &card, self.dpr, p.opacity);
        }
        hits
    }

    /// 远看（中间档、地图档）的同一张卡：纸、卡面、页签、边框、装饰（色带、引号、行号栏、背卡……）、功能记号和近看同一段画，
    /// 纸上的字不画（调用方先把样式里的字调成透明，glance.rs `quiet`），返回（纸的矩形、圆角和角形、装饰让过以后的内容区）：
    /// 放大的标题由 glance.rs 写进内容区。内容区从纸边算（不收内边距）：远看的标题按纸的比例排（lod.rs `title_room`）。
    /// 纸的短边屏上小于 [lod] plain（逻辑像素）时只画纸面和影：装饰、边框、页签、纸棱在这么小时分辨不出，一屏几百张时却是开销的大头。
    pub fn paint_far(&self, out: &mut Vec<Prim>) -> (Rect, [f32; 2], Rect) {
        let k = self.k();
        let r = self.rect();
        let plain = (r[2] - r[0]).min(r[3] - r[1]) < self.theme.lod.plain * self.dpr;
        let mut bare = *self.style;
        if plain {
            (bare.bevel.width, bare.edge.width, bare.stroke.width, bare.hl.tab) = (0.0, 0.0, 0.0, [0.0, 0.0]);
        }
        let s = &bare;
        let mut p = Painter::new(out, self.theme, k, self.dpr, self.seed, s.opacity, self.center);
        let info = self.info(0.0);
        let (mut b, mut decors) = self.geometry(s, k);
        // 内容区（标题写在哪）在省掉装饰之前量：纸缩过 plain 那一下标题不换地方、不重排（glance.rs 按纸的单位排一次）。
        let area = decors.iter().fold(b.rect, |a, d| d.area(a, &b, self.style, &info));
        if plain {
            decors.clear();
            b.rect = r;
            b.r = sheet::radius(s, k, r);
        }
        self.draw_paper(&mut p, s, k, &info, &b, &decors, !plain);
        (b.rect, [b.r, sheet::corner(s.corner, b.r, b.rect, self.theme.lod.corner * self.dpr)], area)
    }

    /// 远看内容区（不画图元，供近/远 LOD 交叉淡化时与 `paint_far` 同一位置叠画远看标题）。
    pub fn far_box(&self) -> (Rect, [f32; 2], Rect) {
        let k = self.k();
        let s = self.style;
        let info = self.info(0.0);
        let (b, decors) = self.geometry(s, k);
        let area = decors.iter().fold(b.rect, |a, d| d.area(a, &b, s, &info));
        (b.rect, [b.r, sheet::corner(s.corner, b.r, b.rect, self.theme.lod.corner * self.dpr)], area)
    }

    /// 只画纸面、卡面纹理、边框、页签、装饰与角标（不画内容槽和页脚），返回装饰让过后的内容区（物理像素）。
    /// 供收集盒、白板托盘与目录视图复用白板卡的同一套外观。
    pub fn paint_shell(&self, out: &mut Vec<Prim>) -> Rect {
        let k = self.k();
        let s = self.style;
        let mut p = Painter::new(out, self.theme, k, self.dpr, self.seed, s.opacity, self.center);
        let info = self.info(0.0);
        let (b, decors) = self.geometry(s, k);
        self.draw_paper(&mut p, s, k, &info, &b, &decors, true);
        decors.iter().fold(b.rect, |a, d| d.area(a, &b, s, &info))
    }

    /// 缩样卡（浮条选项，mini.rs）：纸和纸上的装饰同 paint_shell（装饰的字照写：行号栏的行号），另回纸的矩形、
    /// 内容区（同近看：先让圆角，再让装饰）和标题是不是让装饰占去了（色带：标题写在带里）。
    pub(crate) fn paint_mini(&self, out: &mut Vec<Prim>) -> (Rect, Rect, bool) {
        let k = self.k();
        let s = self.style;
        let mut p = Painter::new(out, self.theme, k, self.dpr, self.seed, s.opacity, self.center);
        let info = self.info(1.0);
        let (b, decors) = self.geometry(s, k);
        self.draw_paper(&mut p, s, k, &info, &b, &decors, true);
        let inset = slots::inset(b.r);
        let area = decors.iter().fold([b.rect[0] + inset, b.rect[1] + inset, b.rect[2] - inset, b.rect[3] - inset], |a, d| d.area(a, &b, s, &info));
        let claimed = decors.iter().any(|d| d.claims(&b, s, &info).contains(&Part::Title));
        (b.rect, area, claimed)
    }

    /// 窄卡标题降一档（ui-redesign.md「白板编辑规矩」改大小）：卡宽按样式单位比，换的只是这一回画的字号。
    fn narrowed(&self) -> NodeStyle {
        let mut narrow = *self.style;
        if narrow.narrow[0] > 0.0 && narrow.size[0] < narrow.narrow[0] {
            narrow.title.size = narrow.narrow[1];
        }
        narrow
    }

    fn info(&self, text_alpha: f32) -> Info<'_> {
        Info { content: self.content, doodles: &self.theme.doodle, kind: self.kind_name, sound: self.sound, wave: &self.theme.wave, text_alpha }
    }

    /// 正文排出来的字占的外框（屏幕像素）：起点和折行同 `slots::layout`（圆角缩进、字栏、`measure::wrap`），没有字就是 None。
    fn ink_rect(&self, s: &NodeStyle, k: f32, rect: Rect) -> Option<Rect> {
        let inset = slots::inset(sheet::radius(s, k, rect));
        let tb = slots::text_box(s, [rect[0] + inset, rect[1] + inset, rect[2] - inset, rect[3] - inset], k);
        let lines = crate::measure::wrap(&self.content.body, s.body.size, s.body.tracking, (tb[2] - tb[0]) / k, s.body.max_lines.round() as usize);
        let wide = lines.iter().map(|l| crate::measure::width(l, s.body.size, s.body.tracking)).fold(0.0, f32::max) * k;
        (wide > 0.0).then(|| [tb[0], tb[1], tb[0] + wide, tb[1] + lines.len() as f32 * s.body.line(k)])
    }

    /// 纸和纸上的装饰（近看、远看同一段）：背卡、闪卡露出的卡边、标题页签垫在纸下面；纸（影、面、棱、纸边）和远看的纸、纸叠同一处画（sheet.rs）；
    /// 栏目条、行号槽压在纸上；边框；引号、大数字；功能记号（mark = false 不画：远看纸小到只剩纸面）；选中光晕（垫在最底下）。
    #[allow(clippy::too_many_arguments)]
    fn draw_paper(&self, p: &mut Painter, s: &NodeStyle, k: f32, info: &Info, b: &Geo, decors: &[&'static dyn skins::Decoration], mark: bool) {
        let [x0, y0, x1, y1] = b.rect;
        // 选中光晕垫在最底下（柔光是阴影，画在纸上会把纸盖灰）：纸四周一圈，圆角跟着这张纸（marks.rs，ui-redesign.md「白板编辑规矩」选中）；平时透明，不画。
        // 没有纸（底色透明，自由文字）：光晕是纸的柔影，中间本该被纸盖住，没纸盖就成了整框的灰；改成只贴着排好的字、用淡的一档（faint）、模糊小一些，像字周围一圈柔光。
        // 正在打字时不画：输入框里的光标就是"在这儿"。
        if s.fill.0[3] > 0.0 {
            crate::marks::glow(&mut *p.out, b.rect, b.r, &s.glow, self.content.locked, &self.theme.doodle, self.dpr, s.opacity);
        } else if s.stroke.width > 0.0 {
            crate::marks::glow_ring(&mut *p.out, b.rect, b.r, &s.glow, self.content.locked, &self.theme.doodle, self.dpr, s.opacity);
        } else if !self.editing
            && let g = (kb_theme::GlowStyle { blur: s.glow.bare_blur, spread: s.glow.bare_pad, color: s.glow.faint, ..s.glow })
            && crate::marks::lit(&g, false, s.opacity)
            && let Some(ink) = self.ink_rect(s, k, b.rect)
        {
            crate::marks::glow(&mut *p.out, ink, g.spread * self.dpr, &g, false, &self.theme.doodle, self.dpr, s.opacity);
        }
        decors.iter().for_each(|d| d.under(p, &b, s));
        // 做成闪卡的卡底下多露一张卡边（T5，ui-redesign.md「闪卡」）：往下露 board_edge[0]、两边各缩 board_edge[1]。
        if self.content.flash && mark && s.fill.0[3] > 0.0 {
            let [edge, inset] = self.theme.recall.board_edge.map(|v| v * k);
            if edge >= 0.5 && x1 - x0 > inset * 2.0 {
                let back = [x0 + inset, y0 + edge, x1 - inset, y1 + edge];
                sheet::paint(p, back, s, s.fill);
            }
        }
        tab(p, s, b.rect, k);
        sheet::paint(p, b.rect, s, s.fill);
        decors.iter().for_each(|d| d.inside(p, &b, s, info));
        // 线框皮肤的细边、草稿的虚线：往卡里收半个线宽，不改卡的尺寸。
        let w = s.stroke.width * k;
        if w > 0.0 {
            let h = w / 2.0;
            p.line(&path::round_rect(x0 + h, y0 + h, x1 - h, y1 - h, (b.r - h).max(0.0)), s.stroke.color, w, s.stroke.dash.0, 0);
        }
        decors.iter().for_each(|d| d.over(p, &b, s, info));
        if let Some(m) = self.skin.mark.as_ref().filter(|_| mark) {
            skins::mark::paint(p, b, m);
        }
        if self.content.locked && mark && s.glow.blur <= 0.0 {
            crate::marks::lock_badge(&mut *p.out, b.rect, &self.theme.edit, &self.theme.doodle, self.dpr, s.opacity);
        }
    }
}

/// 标题页签（[heading.tab]，几何在 decor.rs）。
fn tab(p: &mut Painter, s: &NodeStyle, rect: Rect, k: f32) {
    decor::tab(p.out, &s.hl, rect, k, p.opacity);
}
