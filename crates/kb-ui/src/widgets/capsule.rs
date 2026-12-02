//! 选项胶囊（浮条第二级的卡面、边框、标题装饰、字号、区域样式，ui-redesign.md「白板编辑规矩」浮条）：一枚写着样字的小胶囊，
//! 胶囊本身就是那个样子——底色、边线、标题装饰（荧光笔 / 下划线 / 页签）、字的颜色和大小都取 `look`（调用方按这个选项合好的一张卡的样式）。
//! 外观取部件 `[ui.float_cap]`（悬停、选中照旧），look 只改底色、边、装饰、字色；宽高由调用方给。
//! 样字宽按排版量（和画字同一套），页签缩小倍数 band 在 `[ui.float_cap]`；标题装饰的几何同白板上的卡（kb-scene decor.rs）。
//! 装饰（色带、引号、行号槽、角标）直接调 kb-scene skins 的真装饰：缩样和白板上的卡同一份画法，标题钮的 H 和装饰选项缩样只是缩小了的真卡。

use kb_scene::{
    content::Content,
    decor,
    draw::{Align, Prim, Rect},
    path, pencil, sheet,
    skins::{self, Geo, Info},
    surface,
};
use kb_theme::{Decor, NodeStyle, Part, SurfaceStyle, TextStyle, Theme};

use crate::{Event, Flags, Id, Measure as _, geom, paint::font_of, ui::Ui};

/// 胶囊里画什么：卡面画一张缩小的真卡；装饰（色带、引号……）和标题装饰写样字：装饰是 kb-scene 的真装饰（skins），
/// 标题装饰（荧光笔 / 下划线 / 页签）压在真字上，几何同卡。`Text` 带的装饰是这张卡此刻选着的装饰（标题钮的样子要连它一起显示）。
#[derive(Clone, Copy)]
pub enum Sample<'a> {
    Text(&'a str, Option<Decor>),
    Face,
    Decor(Option<Decor>, &'a str),
}

/// 缩样上的装饰：真装饰 + 它要的几何和内容（样字当标题）。
struct Deco {
    d: Option<&'static dyn skins::Decoration>,
    geo: Geo,
    content: Content,
}

/// 装饰要的内容（样字当标题、主题里的线描图和波形规矩）。
fn info<'a>(theme: &'a Theme, deco: &'a Deco) -> Info<'a> {
    Info { content: &deco.content, doodles: &theme.doodle, kind: "", sound: Default::default(), wave: &theme.wave, text_alpha: 1.0 }
}

/// 装饰的哪一层（skins 的钩子顺序，同 kb-scene node.rs draw_paper）：垫在面下面、面之上边框之下、边框之上。
#[derive(Clone, Copy)]
enum Layer {
    Under,
    Inside,
    Over,
}

impl Deco {
    /// pad：样字离装饰边的留白（小样太窄，不用卡的内边距，取胶囊自己的 `[ui.float_cap]` padding）。
    fn new(decor: Option<Decor>, rect: Rect, r: f32, k: f32, pad: f32, look: &NodeStyle, label: &str) -> Self {
        let geo = Geo { w: rect[2] - rect[0], h: rect[3] - rect[1], k, pad, band: (look.band * k).max(0.0), rect, r };
        Deco { d: decor.map(skins::of), geo, content: Content::parse(label, "", 0) }
    }
}

impl Ui<'_> {
    /// 一级钮：整块是一颗钮（`float_btn`），上面是当前值的小胶囊（样子同 `capsule_body`），底下一行短名字。
    /// 名字行高取 `[ui.float_btn].band`；小胶囊占名字行以上的部分。
    pub fn captioned_capsule(&mut self, id: Id, rect: Rect, name: &str, sample: Sample, look: &NodeStyle, text_scale: f32, flags: Flags) {
        let (r, drawn, _) = self.pressable(id, rect, "float_btn", flags);
        let mini = self.caption_rect(drawn);
        let m = self.look("float_btn", 0).padding * self.dpr / 2.0;
        self.capsule_body(geom::inset(mini, m), sample, look, text_scale);
        self.caption(drawn, name);
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 一级钮（浮条第一层）：整块是一颗钮，里面是当前值的小胶囊，没有字；名字靠悬停签（`[toolbar] tags`）。
    pub fn capsule_button(&mut self, id: Id, rect: Rect, sample: Sample, look: &NodeStyle, text_scale: f32, flags: Flags) {
        let (r, drawn, _) = self.pressable(id, rect, "float_btn", flags);
        let m = self.look("float_btn", 0).padding * self.dpr / 2.0;
        self.capsule_body(geom::inset(drawn, m), sample, look, text_scale);
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 钮名字行以上剩下的那块：小图画在里面。
    fn caption_rect(&mut self, rect: Rect) -> Rect {
        let band = self.look("float_btn", 0).band * self.dpr;
        [rect[0], rect[1], rect[2], rect[3] - band]
    }

    /// 钮底下的一行名字（字取 `float_btn` 的标题样式）；要画在钮之后，免得被钮底盖住。
    fn caption(&mut self, rect: Rect, name: &str) {
        let s = self.look("float_btn", 0);
        let line = s.band * self.dpr;
        self.draw_text([rect[0], rect[3] - line, rect[2], rect[3]], 0.0, name, &s.title, s.opacity, Align::Center);
    }

    /// 胶囊本体：底、边、样子，画在 drawn 里（外观取 `[ui.float_cap]`）。
    fn capsule_body(&mut self, drawn: Rect, sample: Sample, look: &NodeStyle, text_scale: f32) {
        let s = self.look("float_cap", 0);
        let tab_k = s.band;
        let d = self.dpr;
        let op = s.opacity;
        let radius = (s.radius * d).min(geom::width(drawn).min(geom::height(drawn)) / 2.0);
        let inner = geom::inset(drawn, s.padding * d);
        let inner_radius = (radius - s.padding * d).max(0.0);
        let (label, dec) = match sample {
            Sample::Text(l, dec) => (l, dec),
            Sample::Face => return self.mini_card(inner, look, tab_k, op, true, None, ""),
            Sample::Decor(dec, l) => return self.mini_card(inner, look, tab_k, op, false, Some(dec), l),
        };
        let deco = Deco::new(dec, inner, inner_radius, d * tab_k, s.padding * d, look, label);
        // 页签先画、下半截压在胶囊底下，同白板上的卡（decor.rs）。
        decor::tab(self.sink(), &look.hl, inner, d * tab_k, op);
        self.deco_layer(&deco, look, op, Layer::Under);
        // 底色透明（卡面"无色"的那几种）就不盖，露出胶囊自己的底。
        if look.fill.0[3] > 0.0 {
            self.sink().push(Prim::Fill { rect: inner, radius: inner_radius, corner: 1.0, color: look.fill.alpha(op) });
            // 区域样式的材质纹样（小样画法见 surface::swatch）：白板、方格纸、横线纸在胶囊上就分得出。
            surface::swatch(self.sink(), inner, [inner_radius, 1.0], &look.surface, d * tab_k, d, op);
        }
        self.deco_layer(&deco, look, op, Layer::Inside);
        if look.stroke.width > 0.0 {
            pencil::ring(self.sink(), inner, inner_radius, 1.0, look.stroke.color.alpha(op), look.stroke.width * d);
        } else if label.is_empty() || dec.is_some() {

            // 区域样式小样（无字）、带装饰的样字：无框画虚线轮廓，浅色托盘/方格画一道极细轮廓，免得融进浮条底色。
            let edge = self.look("float_cap_hover", 0).stroke;
            if look.fill.0[3] <= 0.0 {
                let lw = edge.width * d;
                let h2 = lw / 2.0;
                let gap = lw * 2.0;
                self.with_painter(0, op, |p| {
                    p.line(&path::round_rect(inner[0] + h2, inner[1] + h2, inner[2] - h2, inner[3] - h2, (inner_radius - h2).max(0.0)), edge.color, lw, [gap, gap], 0);
                });
            } else {
                pencil::ring(self.sink(), inner, inner_radius, 1.0, edge.color.alpha(op), edge.width * d);
            }
        }
        self.deco_layer(&deco, look, op, Layer::Over);
        if label.is_empty() || self.deco_claims(&deco, look) {
            return;
        }
        // 装饰没认领标题（色带才把字写进带里）：字写在装饰让出的内容区正中。
        let area = self.deco_area(&deco, look);
        let mut t = s.title;
        t.size *= text_scale;
        t.color = look.title.color;
        // 标题装饰按字的位置画（行框 = 字号 × 行高，band 是行框里的上下位置）。
        let line = t.line(d);
        let mid = geom::centre(area);
        let (w, top) = (self.st.text.width(label, font_of(&t, &self.theme.global.font), t.size, t.weight, t.tracking) * d, mid[1] - line / 2.0);
        decor::line_marks(self.sink(), &look.hl, [mid[0] - w / 2.0, w], [top, line], d, op);
        self.draw_text(area, 0.0, label, &t, op, Align::Center);
    }

    /// 装饰的一层画在缩样上（kb-scene skins 的钩子，和白板上的卡同一份）。
    fn deco_layer(&mut self, deco: &Deco, look: &NodeStyle, op: f32, at: Layer) {
        let Some(dec) = deco.d else { return };
        let theme = self.theme;
        let info = info(theme, deco);
        self.with_painter(0, op, |p| {
            p.k = deco.geo.k;
            match at {
                Layer::Under => dec.under(p, &deco.geo, look),
                Layer::Inside => dec.inside(p, &deco.geo, look, &info),
                Layer::Over => dec.over(p, &deco.geo, look, &info),
            }
        });
    }

    /// 装饰让过位置以后的内容区。
    fn deco_area(&self, deco: &Deco, look: &NodeStyle) -> Rect {
        deco.d.map_or(deco.geo.rect, |d| d.area(deco.geo.rect, &deco.geo, look, &info(self.theme, deco)))
    }

    /// 装饰自己把标题画掉了（色带）。
    fn deco_claims(&self, deco: &Deco, look: &NodeStyle) -> bool {
        deco.d.is_some_and(|d| d.claims(&deco.geo, look, &info(self.theme, deco)).contains(&Part::Title))
    }

    /// 缩小的一张卡（卡面 / 装饰的样子）：纸（影、面、棱、纸边）走 `sheet::paint`，边框是卡上同一条线（宽、色、虚线按真值，不缩）。
    /// `is_face = true`（卡面）直接展示原本纸面纹理与底色，并补细轮廓免得白卡融进浮条；
    /// `decor_opt = Some(dec)`（装饰）用 kb-scene 的真装饰画（色带 / 引号 / 行号槽 / 数字角标），样字当标题写进卡里。
    #[allow(clippy::too_many_arguments)]
    fn mini_card(&mut self, inner: Rect, look: &NodeStyle, shrink: f32, op: f32, is_face: bool, decor_opt: Option<Option<Decor>>, label: &str) {
        let d = self.dpr;
        let k = d * shrink;
        let rect = geom::inset(inner, 2.0 * d);
        let fallback_edge = self.look("float_cap_hover", 0).stroke;
        let r = sheet::radius(look, k, rect);
        let deco = Deco::new(decor_opt.flatten(), rect, r, k, self.look("float_cap", 0).padding * d, look, label);
        self.deco_layer(&deco, look, op, Layer::Under);
        self.with_painter(0, op, |p| {
            p.k = k;
            // 页签先画、下半截压在纸下。
            decor::tab(p.out, &look.hl, rect, k, op);
            // 纸面纹样不按真比例画（小卡上只剩一条线），换成小样（surface::swatch）。
            let paper = NodeStyle { surface: SurfaceStyle::default(), ..*look };
            sheet::paint(p, rect, &paper, look.fill);
            let corner = sheet::corner(look.corner, r, rect, p.corner_min);
            surface::swatch(p.out, rect, [r, corner], &look.surface, k, d, op);
        });
        self.deco_layer(&deco, look, op, Layer::Inside);
        let lw = fallback_edge.width * d;
        self.with_painter(0, op, |p| {
            let line = look.stroke.width * d;
            if line > 0.0 {
                let h2 = line / 2.0;
                p.line(&path::round_rect(rect[0] + h2, rect[1] + h2, rect[2] - h2, rect[3] - h2, (r - h2).max(0.0)), look.stroke.color, line, look.stroke.dash.0.map(|v| v * d), 0);
            } else {
                let h2 = lw / 2.0;
                let gap = lw * 2.0;
                let dash = if is_face || decor_opt.is_some() { [0.0, 0.0] } else { [gap, gap] };
                p.line(&path::round_rect(rect[0] + h2, rect[1] + h2, rect[2] - h2, rect[3] - h2, (r - h2).max(0.0)), fallback_edge.color, lw, dash, 0);
            }
        });
        self.deco_layer(&deco, look, op, Layer::Over);
        if !label.is_empty() && !self.deco_claims(&deco, look) {
            let t = TextStyle { size: look.title.size * shrink, ..look.title };
            let area = self.deco_area(&deco, look);
            self.draw_text(area, 0.0, label, &t, op, Align::Center);
        }
    }
}
