//! 选项胶囊（浮条第二级的卡面、边框、标题装饰、字号、区域样式，ui-redesign.md「白板编辑规矩」浮条）：一枚写着样字的小胶囊，
//! 胶囊本身就是那个样子——底色、边线、标题装饰（荧光笔 / 下划线 / 页签）、字的颜色和大小都取 `look`（调用方按这个选项合好的一张卡的样式）。
//! 外观取部件 `[ui.float_cap]`（悬停、选中照旧），look 只改底色、边、装饰、字色；宽高由调用方给。
//! 样字只有一两个字符，不为它接排版库：字宽按字数估，估算倍数 em 和页签缩小倍数 band 都在 `[ui.float_cap]`；标题装饰的几何同白板上的卡（kb-scene decor.rs）。

use kb_scene::{
    decor,
    draw::{Align, Prim, Rect},
    path, pencil, sheet, surface,
};
use kb_theme::{Decor, NodeStyle, SurfaceStyle};

use crate::{Event, Flags, Id, geom, ui::Ui};

/// 胶囊里画什么：卡面、边框、装饰画一张缩小的真卡（和白板上同一个画法，不写样字），字号、标题装饰和区域样式写样字（标题装饰压在真字上，几何同卡）。
#[derive(Clone, Copy)]
pub enum Sample<'a> {
    Text(&'a str),
    Face,
    Border,
    Decor(Option<Decor>),
}

impl Ui<'_> {
    /// text_scale：字号相对部件字号的倍数（"字号"那组选项用，其余传 1）。
    pub fn capsule(&mut self, id: Id, rect: Rect, sample: Sample, look: &NodeStyle, text_scale: f32, flags: Flags) {
        let (r, drawn, _) = self.pressable(id, rect, "float_cap", flags);
        self.capsule_body(drawn, sample, look, text_scale);
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 一级钮：整块是一颗钮（`float_btn`），上面是当前值的小胶囊（样子同 `capsule`），底下一行短名字。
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

    /// 钮名字行以上剩下的那块：小图画在里面。
    pub fn caption_rect(&mut self, rect: Rect) -> Rect {
        let band = self.look("float_btn", 0).band * self.dpr;
        [rect[0], rect[1], rect[2], rect[3] - band]
    }

    /// 钮底下的一行名字（字取 `float_btn` 的标题样式）；要画在钮之后，免得被钮底盖住。
    pub fn caption(&mut self, rect: Rect, name: &str) {
        let s = self.look("float_btn", 0);
        let line = s.band * self.dpr;
        self.draw_text([rect[0], rect[3] - line, rect[2], rect[3]], 0.0, name, &s.title, s.opacity, Align::Center);
    }

    /// 菜单行里一小块真卡面（和胶囊、白板同一个画法）：画在 rect 正中。
    pub fn face_swatch(&mut self, rect: Rect, look: &NodeStyle) {
        let s = self.look("float_cap", 0);
        self.mini_card(rect, look, s.band, s.opacity, true, None);
    }

    /// 胶囊本体：底、边、样子，画在 drawn 里（外观取 `[ui.float_cap]`）。
    fn capsule_body(&mut self, drawn: Rect, sample: Sample, look: &NodeStyle, text_scale: f32) {
        let s = self.look("float_cap", 0);
        let (em, tab_k) = (s.em, s.band);
        let d = self.dpr;
        let op = s.opacity;
        let radius = (s.radius * d).min(geom::width(drawn).min(geom::height(drawn)) / 2.0);
        let inner = geom::inset(drawn, s.padding * d);
        let inner_radius = (radius - s.padding * d).max(0.0);
        let label = match sample {
            Sample::Text(l) => l,
            Sample::Face => return self.mini_card(inner, look, tab_k, op, true, None),
            Sample::Border => return self.mini_card(inner, look, tab_k, op, false, None),
            Sample::Decor(dec) => return self.mini_card(inner, look, tab_k, op, false, Some(dec)),
        };
        // 页签先画、下半截压在胶囊底下，同白板上的卡（decor.rs）。
        decor::tab(self.sink(), &look.hl, inner, d * tab_k, op);
        // 底色透明（卡面"无色"的那几种）就不盖，露出胶囊自己的底。
        if look.fill.0[3] > 0.0 {
            self.sink().push(Prim::Fill { rect: inner, radius: inner_radius, corner: 1.0, color: look.fill.alpha(op) });
            // 区域样式的材质纹样（小样画法见 surface::swatch）：白板、方格纸、横线纸在胶囊上就分得出。
            surface::swatch(self.sink(), inner, [inner_radius, 1.0], &look.surface, d * tab_k, d, op);
        }
        if look.stroke.width > 0.0 {
            pencil::ring(self.sink(), inner, inner_radius, 1.0, look.stroke.color.alpha(op), look.stroke.width * d);
        } else if label.is_empty() {
            // 区域样式小样（无字）：无框画虚线轮廓，浅色托盘/方格画一道极细轮廓，免得融进浮条底色。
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
        if label.is_empty() {
            return;
        }
        let mut t = s.title;
        t.size *= text_scale;
        t.color = look.title.color;
        // 标题装饰按字的位置画（行框 = 字号 × 行高，band 是行框里的上下位置）。
        let line = t.line(d);
        let mid = geom::center(inner);
        let (w, top) = (label.chars().count() as f32 * t.size * em * d, mid[1] - line / 2.0);
        decor::line_marks(self.sink(), &look.hl, [mid[0] - w / 2.0, w], [top, line], d, op);
        self.draw_text(inner, 0.0, label, &t, op, Align::Center);
    }

    /// 缩小的一张卡（卡面 / 边框 / 装饰的样子）：纸（影、面、棱、纸边）走 `sheet::paint`，边框是卡上同一条线（宽、色、虚线按真值，不缩）。
    /// `is_face = true`（卡面）直接展示原本纸面纹理与底色（不叠多余横杠），并补细轮廓免得白卡融进浮条；
    /// `decor = Some(dec)`（装饰）在微缩卡片上画出对应装饰（色带 / 大引号 / 行号槽 / 数字角标）。
    fn mini_card(&mut self, inner: Rect, look: &NodeStyle, shrink: f32, op: f32, is_face: bool, decor_opt: Option<Option<Decor>>) {
        let d = self.dpr;
        let k = d * shrink;
        let rect = geom::inset(inner, 2.0 * d);
        let fallback_edge = self.look("float_cap_hover", 0).stroke;
        self.with_painter(0, op, |p| {
            p.k = k;
            // 页签先画、下半截压在纸下。
            decor::tab(p.out, &look.hl, rect, k, op);
            // 纸面纹样不按真比例画（小卡上只剩一条线），换成小样（surface::swatch）。
            let paper = NodeStyle { surface: SurfaceStyle::default(), ..*look };
            sheet::paint(p, rect, &paper, look.fill);
            let r = sheet::radius(look, k, rect);
            let corner = sheet::corner(look.corner, r, rect, p.corner_min);
            surface::swatch(p.out, rect, [r, corner], &look.surface, k, d, op);
            let (rw, rh) = (rect[2] - rect[0], rect[3] - rect[1]);
            let lw = fallback_edge.width * d;
            if let Some(dec) = decor_opt {
                let accent = if look.accent.0[3] > 0.0 { look.accent.alpha(op) } else { look.title.color.alpha(op) };
                match dec {
                    Some(Decor::Band) => {
                        let bh = rh * 0.5 * 0.5 + lw;
                        p.out.push(Prim::Clip { rect, radius: r, corner });
                        p.out.push(Prim::Fill { rect: [rect[0], rect[1], rect[2], rect[1] + bh], radius: 0.0, corner: 1.0, color: accent });
                        p.out.push(Prim::Unclip);
                    }
                    Some(Decor::Gutter) => {
                        let gw = rw * 0.5 * 0.5 + lw;
                        let fill = if look.fill2.0[3] > 0.0 { look.fill2.alpha(op) } else { fallback_edge.color.alpha(op / 2.0) };
                        p.out.push(Prim::Clip { rect, radius: r, corner });
                        p.out.push(Prim::Fill { rect: [rect[0], rect[1], rect[0] + gw, rect[3]], radius: 0.0, corner: 1.0, color: fill });
                        p.out.push(Prim::Line { points: vec![[rect[0] + gw, rect[1]], [rect[0] + gw, rect[3]]], color: accent, width: lw });
                        p.out.push(Prim::Unclip);
                    }
                    Some(Decor::QuoteMark) => {
                        let q = (rh * 0.5 * 0.5 + lw).max(lw * 2.0);
                        let pad = lw * 2.0;
                        let y0 = rect[1] + pad;
                        for i in 0..2 {
                            let x = rect[0] + pad + i as f32 * (q / 2.0 + lw);
                            p.out.push(Prim::Fill { rect: [x, y0, x + q / 2.0, y0 + q], radius: lw, corner: 1.0, color: accent });
                        }
                    }
                    Some(Decor::Numeral) => {
                        let b = (rh * 0.5 * 0.5 + lw).max(lw * 2.0);
                        let pad = lw * 2.0;
                        p.out.push(Prim::Fill { rect: [rect[2] - pad - b, rect[1] + pad, rect[2] - pad, rect[1] + pad + b], radius: b / 2.0, corner: 1.0, color: accent });
                    }
                    Some(Decor::TitleFill) => {
                        let bar_h = (rh * 0.5 * 0.5).max(lw * 2.0);
                        let pad_x = lw * 2.0;
                        let cy = (rect[1] + rect[3]) / 2.0;
                        p.out.push(Prim::Fill {
                            rect: [rect[0] + pad_x, cy - bar_h / 2.0, rect[2] - pad_x, cy + bar_h / 2.0],
                            radius: bar_h / 2.0,
                            corner: 1.0,
                            color: accent,
                        });
                    }
                    _ => {}
                }
            }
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
    }
}
