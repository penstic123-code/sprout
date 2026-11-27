//! 标题自动链接点开后浮出的卡片预览：一块小面板，标题一行（可点：去白板上找这张卡），下面是正文开头几行。
//! 画在最上层（弹出层，登记它的矩形：压着的东西点不到）。点面板外面或按 Esc 发 Picked(id.part("away"), 0)，点标题发 Picked(id.part("title"), 0)；
//! 开不开由调用方持有。外观在主题 [ui.link_preview]：size[0] 宽、size[1] 标题和正文的间距、
//! title / body 字样（body 的 max_lines = 最多几行）、悬停时标题变色写在 [ui.link_preview_hover]。

use kb_scene::draw::{Align, Prim, Rect, Text};

use crate::{Event, Flags, Id, Key, Layer, flow, geom, markdown::Mark, measure::Measure, ui::Ui};

impl Ui<'_> {
    /// from 是被点的那段链接文字的位置，面板贴在它下面（放不下就放上面）；bounds 是面板不能越出的范围。物理像素。
    pub fn link_preview(&mut self, id: Id, from: Rect, bounds: Rect, title: &str, body: &str, m: &mut dyn Measure) {
        self.layer(Layer::POPUP, |ui| ui.preview(id, from, bounds, title, body, m));
    }

    fn preview(&mut self, id: Id, from: Rect, bounds: Rect, title: &str, body: &str, m: &mut dyn Measure) {
        let base = self.look("link_preview", 0);
        let d = self.dpr;
        let font = crate::paint::font_of(&base.body, &self.theme.global.font).to_string();
        let pad = base.padding * d;
        let width = (base.size[0] * d).min(geom::width(bounds));
        let b = &base.body;
        let face = |_: Mark| (b.size, b.weight, b.tracking);
        let flowed = flow::flow(&[(Mark::Plain, body.to_string())], (width - 2.0 * pad) / d, &font, &face, m);
        let lines: Vec<_> = flowed.lines.into_iter().filter(|l| !l.is_empty()).take(b.max_lines.round().max(0.0) as usize).collect();
        let (title_h, line_h) = (base.title.line(d), b.line(d));
        let gap = if lines.is_empty() { 0.0 } else { base.size[1] * d };
        let height = pad + title_h + gap + lines.len() as f32 * line_h + pad;
        let x = from[0].clamp(bounds[0], (bounds[2] - width).max(bounds[0]));
        let y = if from[3] + height <= bounds[3] { from[3] } else { (from[1] - height).max(bounds[1]) };
        let rect = [x, y, x + width, y + height];

        let inside = self.input.pointer.is_some_and(|p| geom::contains(rect, p));
        if (self.input.pressed && !inside) || self.input.key(Key::Escape) {
            self.emit(Event::Picked(id.part("away"), 0));
        }
        self.claim(rect);
        self.draw_box(id, rect, &base);
        let head = [rect[0], rect[1], rect[2], rect[1] + pad + title_h];
        let tid = id.part("title");
        let r = self.interact(tid, head, true);
        let st = self.style(tid, "link_preview", &r, Flags::default());
        let (title, fade) = self.theme.shown_title(title);
        self.draw_text([rect[0], rect[1] + pad, rect[2], rect[1] + pad + title_h], pad, title, &st.title, st.opacity * fade, Align::Start);
        let mut top = rect[1] + pad + title_h + gap;
        for segs in &lines {
            for seg in segs {
                self.sink().push(Prim::Text(Text {
                    text: seg.text.clone(),
                    font: font.clone(),
                    origin: [rect[0] + pad + seg.x * d, top],
                    size: b.size,
                    weight: b.weight,
                    line_height: b.line_height,
                    max_width: f32::INFINITY,
                    max_lines: 1,
                    align: Align::Start,
                    color: b.color.alpha(b.opacity * base.opacity),
                    scale: d,
                    stroke: b.stroke,
                    tracking: b.tracking,
                    spans: Vec::new(),
                }));
            }
            top += line_h;
        }
        if r.clicked {
            self.emit(Event::Picked(tid, 0));
        }
    }
}
