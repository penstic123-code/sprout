//! 选项胶囊（浮条第二级的卡面、标题、类型、字号、区域样式，ui-redesign.md「白板编辑规矩」浮条）：一枚小胶囊，胶囊本身就是那个样子。
//! `look` 是调用方按这个选项合好的一张中性卡的样式（只有这一项不同，别的都是默认：样子不跟选区别的设置走）。
//! 外观取部件 `[ui.float_cap]`（悬停、选中照旧），look 只改底色、边、字色；宽高由调用方给。
//! 标题、类型画缩样卡（kb-scene mini.rs：真卡的纸和装饰 + 假字），卡面画一张缩小的纸，字号写样字，区域样式画材质小样；
//! 纸面纹样缩小倍数 band 在 `[ui.float_cap]`。

use kb_scene::{
    draw::{Align, Prim, Rect},
    mini, path, pencil, sheet, surface,
};
use kb_theme::{NodeStyle, Skin, SurfaceStyle};

use crate::{Event, Flags, Id, geom, ui::Ui};

/// 胶囊里画什么。
#[derive(Clone, Copy)]
pub enum Sample<'a> {
    /// 样字（字号的 Aa）；空串 = 只画底和材质小样（区域样式）。
    Text(&'a str),
    /// 卡面：一张缩小的纸。
    Face,
    /// 标题、类型：缩样卡，穿着这套皮肤（标题装饰带的装饰已合进去，Theme::dressed）。
    Card(&'a Skin),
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
        let d = self.dpr;
        let op = s.opacity;
        let radius = (s.radius * d).min(geom::width(drawn).min(geom::height(drawn)) / 2.0);
        let inner = geom::inset(drawn, s.padding * d);
        let inner_radius = (radius - s.padding * d).max(0.0);
        let label = match sample {
            Sample::Text(l) => l,
            Sample::Face => return self.mini_face(inner, look, d * s.band, op),
            Sample::Card(skin) => return self.mini_card(inner, look, skin, op),
        };
        // 底色透明（卡面"无色"的那几种）就不盖，露出胶囊自己的底。
        if look.fill.0[3] > 0.0 {
            self.sink().push(Prim::Fill { rect: inner, radius: inner_radius, corner: 1.0, color: look.fill.alpha(op) });
            // 区域样式的材质纹样（小样画法见 surface::swatch）：白板、方格纸、横线纸在胶囊上就分得出。
            surface::swatch(self.sink(), inner, [inner_radius, 1.0], &look.surface, d * s.band, d, op);
        }
        if look.stroke.width > 0.0 {
            pencil::ring(self.sink(), inner, inner_radius, 1.0, look.stroke.color.alpha(op), look.stroke.width * d);
        } else if label.is_empty() {
            // 区域样式小样（无字）：无框画虚线轮廓，浅色托盘 / 方格画一道极细轮廓，免得融进浮条底色。
            self.edge(inner, inner_radius, look.fill.0[3] <= 0.0, op);
        }
        if label.is_empty() {
            return;
        }
        let mut t = s.title;
        t.size *= text_scale;
        t.color = look.title.color;
        self.draw_text(inner, 0.0, label, &t, op, Align::Center);
    }

    /// 没有边线的小样补一道极细轮廓（悬停胶囊那条线），dashed = 虚线（"无框"那种没有底的）。
    fn edge(&mut self, rect: Rect, r: f32, dashed: bool, op: f32) {
        let edge = self.look("float_cap_hover", 0).stroke;
        let lw = edge.width * self.dpr;
        let h2 = lw / 2.0;
        let dash = if dashed { [lw * 2.0, lw * 2.0] } else { [0.0, 0.0] };
        self.with_painter(0, op, |p| {
            p.line(&path::round_rect(rect[0] + h2, rect[1] + h2, rect[2] - h2, rect[3] - h2, (r - h2).max(0.0)), edge.color, lw, dash, 0);
        });
    }

    /// 卡面的样子：一张缩小的纸（影、面、棱、纸边走 `sheet::paint`），纸面纹样换成小样（真比例在小卡上只剩一条线），白纸补细轮廓免得融进浮条。
    fn mini_face(&mut self, inner: Rect, look: &NodeStyle, k: f32, op: f32) {
        let d = self.dpr;
        let rect = geom::inset(inner, 2.0 * d);
        let r = sheet::radius(look, k, rect);
        self.with_painter(0, op, |p| {
            p.k = k;
            let paper = NodeStyle { surface: SurfaceStyle::default(), ..*look };
            sheet::paint(p, rect, &paper, look.fill);
            let corner = sheet::corner(look.corner, r, rect, p.corner_min);
            surface::swatch(p.out, rect, [r, corner], &look.surface, k, d, op);
        });
        self.edge(rect, r, false, op);
    }

    /// 标题、类型的样子：缩样卡（kb-scene mini.rs，白板卡同一份纸和装饰 + 假字）；没有边线的补细轮廓。
    fn mini_card(&mut self, inner: Rect, look: &NodeStyle, skin: &Skin, op: f32) {
        let d = self.dpr;
        let rect = geom::inset(inner, 2.0 * d);
        let theme = self.theme;
        mini::paint(self.sink(), theme, look, skin, rect, d, op);
        if look.stroke.width <= 0.0 {
            let k = geom::width(rect) / theme.float_bar.mini.card;
            self.edge(rect, sheet::radius(look, k, rect), false, op);
        }
    }
}
