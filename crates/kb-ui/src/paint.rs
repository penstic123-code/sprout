//! 画法：一块样式 → 两层落影、面（棱、凹槽）、边框、键盘焦点圈；文字和图标。主题里的尺寸是逻辑像素，这里统一乘 dpr。
//! 影和面和白板的纸同一个函数（kb-scene sheet.rs），控件和卡片是同一种材质。

use kb_scene::{
    draw::{Align, Color, Point, Prim, Rect, Text},
    painter::Painter,
    pencil::Pen,
    sheet,
};
use kb_theme::{NodeStyle, Sides, TextStyle};

use crate::{Icon, Id, geom, ui::Ui};

pub(crate) fn fade(c: Color, opacity: f32) -> Color {
    [c[0], c[1], c[2], c[3] * opacity]
}

/// 文字用哪个字体：样式里写了（主题 font = "$font_note" 之类）就用它，没写用全局字体。和白板 Painter::text 同一条规则，
/// 所以界面里哪段字是手写体全由主题决定。
pub fn font_of<'a>(t: &'a TextStyle, global: &'a str) -> &'a str {
    if t.font.0.is_empty() { global } else { t.font.0 }
}

impl Ui<'_> {
    /// 画底：缩放围着中心、上浮往上。返回实际画出的矩形。
    pub(crate) fn draw_box(&mut self, id: Id, rect: Rect, s: &NodeStyle) -> Rect {
        let d = self.dpr;
        let r = self.placed(rect, s);
        // 圆角最多到短边的一半：r_pill（999）就读作胶囊，圆钮就是圆。
        let radius = (s.radius * d).min(geom::width(r).min(geom::height(r)) / 2.0);
        let pencil = self.theme.pencil;
        let corner_min = self.theme.lod.corner * d;
        let out = self.sink();
        // 一档成对的高度（[elev.*]）：环境影、接触影在下，面和棱、凹槽在上。底色透明（平放的行）就什么都不垫。
        if s.fill.0[3] > 0.0 {
            for sh in [&s.shadow2, &s.shadow] {
                sheet::under(out, r, radius, sh, d, fade(sh.color.0, s.opacity));
            }
            let shape = [radius, sheet::corner(s.corner, radius, r, corner_min)];
            sheet::face(out, r, shape, s.fill, &s.bevel, &s.well, d, s.opacity);
        }
        // 纸外缘：浮在界面上的纸（用户的消息气泡）和白板卡片同一个字段、同一支笔，只有一圈细边、不加影子。
        if s.edge.width > 0.0 {
            Pen { pencil: &pencil, color: fade(s.edge.color.0, s.opacity), width: s.edge.width * d, dpr: d, seed: id.0 }.border(out, r, radius, d, false, [0.0, 0.0]);
        }
        // 边框和白板卡片同一个入口（同一套铅笔笔触）；只画一边时是一条贴着内沿的直线，没有笔触（输入框底线、聊天栏右边）。
        let color = fade(s.stroke.color.0, s.opacity);
        let width = s.stroke.width * d;
        let half = width / 2.0;
        match s.stroke.sides {
            Sides::All => Pen { pencil: &pencil, color, width, dpr: d, seed: id.0 }.border(out, r, radius, d, false, [0.0, 0.0]),
            _ if width <= 0.0 => {}
            Sides::Bottom => out.push(Prim::Line { points: vec![[r[0], r[3] - half], [r[2], r[3] - half]], color, width }),
            Sides::Right => out.push(Prim::Line { points: vec![[r[2] - half, r[1]], [r[2] - half, r[3]]], color, width }),
        }
        // 左边的竖线：贴着框的左沿，全高。
        let lead = s.lead.width * d;
        if lead > 0.0 {
            out.push(Prim::Line { points: vec![[r[0] + lead / 2.0, r[1]], [r[0] + lead / 2.0, r[3]]], color: fade(s.lead.color.0, s.opacity), width: lead });
        }
        // 键盘焦点圈：离面 ring_gap 的一圈，圆角跟着往外长（[ui.state.focus]，平时宽 0）。平放的行没有面也照样画。
        let ring = s.ring.width * d;
        if ring > 0.0 {
            let g = s.ring_gap * d + ring / 2.0;
            let rect = [r[0] - g, r[1] - g, r[2] + g, r[3] + g];
            Pen { pencil: &pencil, color: fade(s.ring.color.0, s.opacity), width: ring, dpr: d, seed: id.0 }.border(out, rect, radius + g, d, false, [0.0, 0.0]);
        }
        r
    }

    /// 样式 s 下这一块实际占的矩形：缩放围着中心、上浮往上。
    pub(crate) fn placed(&self, rect: Rect, s: &NodeStyle) -> Rect {
        let [cx, cy] = geom::center(rect);
        let (w, h) = (geom::width(rect) * s.scale, geom::height(rect) * s.scale);
        let cy = cy - s.lift * self.dpr;
        [cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0]
    }

    /// 借白板的画笔画一次（胶带、荧光笔、小图标这些和卡片共用的画法）：一个尺寸单位 = 一个逻辑像素。
    pub(crate) fn with_painter(&mut self, seed: u64, opacity: f32, f: impl FnOnce(&mut Painter)) {
        let theme = self.theme;
        let d = self.dpr;
        let mut p = Painter {
            out: self.sink(),
            k: d,
            dpr: d,
            pencil: &theme.pencil,
            seed,
            opacity,
            anchor: [0.0, 0.0],
            font: &theme.global.font,
            font_mono: &theme.global.font_mono,
            doodles: &theme.doodle,
            corner_min: theme.lod.corner * d,
            dry: false,
        };
        f(&mut p);
    }

    /// 一行文字，垂直居中在 rect 里；左右各留 pad（物理像素）。
    pub(crate) fn draw_text(&mut self, rect: Rect, pad: f32, text: &str, t: &TextStyle, opacity: f32, align: Align) {
        self.draw_spans(rect, pad, text, t, opacity, align, Vec::new());
    }

    /// 同 draw_text，带行内样式（搜索命中的字）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_spans(&mut self, rect: Rect, pad: f32, text: &str, t: &TextStyle, opacity: f32, align: Align, spans: Vec<kb_scene::draw::Span>) {
        let color = fade(t.color.0, t.opacity * opacity);
        if text.is_empty() || color[3] <= 0.0 {
            return;
        }
        let d = self.dpr;
        let y = geom::center(rect)[1] - t.size * t.line_height * d / 2.0;
        let font = font_of(t, &self.theme.global.font).to_string();
        self.sink().push(Prim::Text(Text {
            text: text.to_string(),
            font,
            origin: [rect[0] + pad, y],
            size: t.size,
            weight: t.weight,
            line_height: t.line_height,
            max_width: ((geom::width(rect) - 2.0 * pad) / d).max(0.0),
            max_lines: 1,
            align,
            color,
            scale: d,
            stroke: t.stroke,
            tracking: t.tracking,
            spans,
        }));
    }

    /// 图标画在 rect 正中：主题 [doodle.<名>] 里的线描小图标，和卡片同一个画法（kb-scene doodle.rs）；大小和线宽取主题 [ui.icon]，颜色由所属控件给（跟着文字色走，
    /// 实心墨块上就是挖白的图标）。名字不在主题里就不画。
    pub(crate) fn draw_icon(&mut self, icon: Icon, rect: Rect, color: Color) {
        self.draw_icon_as(icon, rect, color, "icon");
    }

    /// 同 draw_icon，大小和线宽取部件 part（勾选里的小勾比界面图标小、线粗一点：[ui.check_mark]）。
    pub(crate) fn draw_icon_as(&mut self, icon: Icon, rect: Rect, color: Color, part: &str) {
        self.draw_icon_tinted(icon, rect, color, None, part);
    }

    /// 同 draw_icon_as，图标有淡彩层时（主题 [doodle.<名>] 的 tint）垫上 tint 色（导航当前项的图标带一点色）。
    pub(crate) fn draw_icon_tinted(&mut self, icon: Icon, rect: Rect, color: Color, tint: Option<Color>, part: &str) {
        let name = icon.doodle();
        let Some(doodle) = self.theme.doodle.get(name) else { return };
        let spec = self.look(part, 0);
        let d = self.dpr;
        let [cx, cy] = geom::center(rect);
        let size = spec.size[0] * d;
        // 线宽是屏上逻辑像素（[ui.icon] stroke = $w_ico），只乘 dpr、不随图标大小变。
        let ink = kb_scene::doodle::Ink { ink: color, paper: color, tint, width: spec.stroke.width * d };
        kb_scene::doodle::paint(self.sink(), doodle, [cx - size / 2.0, cy - size / 2.0], size, &ink);
    }

    /// 和 draw_icon 一样摆在图标框里，只是折线来自数据（主题里画笔、贴纸自带的图标）。
    pub(crate) fn draw_lines(&mut self, lines: &[Vec<Point>], rect: Rect, color: Color) {
        let spec = self.look("icon", 0);
        let d = self.dpr;
        let [cx, cy] = geom::center(rect);
        let [w, h] = spec.size.map(|v| v * d);
        let at = |p: &Point| [cx - w / 2.0 + p[0] * w, cy - h / 2.0 + p[1] * h];
        let width = spec.stroke.width * d;
        for line in lines {
            self.sink().push(Prim::Line { points: line.iter().map(at).collect(), color, width });
        }
    }
}
