//! 小片：选中的卡 / 框在聊天里的样子（design/ai-demo.md「AI 读选中」）。一枚小片 = 缩影 + 标题（+ ×）；一排小片自动换行，
//! 超过主题给的行数就收成末尾的"+N"。输入框上方那一排有 ×，发出去后在用户那句话下面画同样的一排（没有 ×，靠右）。
//! 排版（`chips_layout`，逻辑像素）和画（`Ui::draw_chips`）分开：排版结果随消息缓存，画只按它摆。样子全在 `[ui.chat_chips]`、`[ui.chat_chip*]`。

use kb_scene::draw::{Align, Point, Prim, Rect};
use kb_theme::NodeStyle;

use crate::{Flags, Icon, Id, Measure, fit, paint::fade, ui::Ui};

/// 一枚小片要的数据：标题（空的按"未命名"显示）、是不是框（缩影换托盘）、缩影上标题线的颜色（区域色；None = 用 mini 自己的淡线色）。
#[derive(Clone, Copy, Debug)]
pub struct Chip<'a> {
    pub title: &'a str,
    pub frame: bool,
    pub color: Option<[f32; 4]>,
}

/// 排好的一排（逻辑像素，原点是这一排的左上角）：每枚显示的小片的矩形，和收起的"+N"。
#[derive(Clone, Debug, Default)]
pub struct ChipsLayout {
    pub rects: Vec<Rect>,
    /// 超出行数被收起的个数和它那枚小片的位置。
    pub more: Option<(usize, Rect)>,
    /// 占了几行（含收起的"+N"那枚）。
    pub rows: usize,
    pub h: f32,
}

/// 排版和画用的几份样式，每帧读一次。
pub struct ChipLooks {
    chip: NodeStyle,
    mini: NodeStyle,
    /// 框的缩影 = 卡的缩影叠上 `[ui.chat_chip_mini_frame]`（只换托盘色和凹下去，大小、圆角、不透明度跟卡的走）。
    mini_frame: NodeStyle,
    x: NodeStyle,
    rows: NodeStyle,
}

impl ChipLooks {
    /// 最多排几行（超出收成"+N"）；不调就用主题 `[ui.chat_chips]` 的行数。
    pub fn max_rows(mut self, n: usize) -> Self {
        self.rows.size[0] = n as f32;
        self
    }

    /// 一排小片和上下邻居（气泡、输入框）的距离。
    pub fn gap(&self) -> f32 {
        self.rows.size[1]
    }
}

impl Ui<'_> {
    pub fn chip_looks(&mut self) -> ChipLooks {
        ChipLooks { chip: self.look("chat_chip", 0), mini: self.look("chat_chip_mini", 0), mini_frame: self.theme.ui_style("chat_chip_mini", &["frame"]), x: self.look("chat_chip_x", 0), rows: self.look("chat_chips", 0) }
    }

    /// 画一排：origin 是排的左上角（物理像素），layout 来自 `chips_layout`；removable 时每枚带 ×（点了发 `Clicked(id.child(i).part("x"))`）。
    pub fn draw_chips(&mut self, id: Id, origin: Point, lay: &ChipsLayout, looks: &ChipLooks, chips: &[Chip], removable: bool, opacity: f32) {
        let d = self.dpr;
        let at = |r: &Rect| [origin[0] + r[0] * d, origin[1] + r[1] * d, origin[0] + r[2] * d, origin[1] + r[3] * d];
        let c = &looks.chip;
        let style = NodeStyle { opacity: c.opacity * opacity, ..c.clone() };
        let (pad, gap) = (c.padding * d, c.band * d);
        for (i, (chip, r)) in chips.iter().zip(&lay.rects).enumerate() {
            let r = at(r);
            self.draw_box(id.child(i), r, &style);
            let ms = if chip.frame { &looks.mini_frame } else { &looks.mini };
            let (mw, mh) = (looks.mini.size[0] * d, looks.mini.size[1] * d);
            let my = (r[1] + r[3] - mh) / 2.0;
            let mini = [r[0] + pad, my, r[0] + pad + mw, my + mh];
            self.draw_box(id.child(i).part("mini"), mini, &NodeStyle { opacity: ms.opacity * opacity, ..ms.clone() });
            if !chip.frame {
                let m = &looks.mini;
                let (p, bar_h, line_h) = (m.padding * d, m.band * d, m.lead.width * d);
                let bar = [mini[0] + p, mini[1] + p, mini[2] - 2.0 * p, mini[1] + p + bar_h];
                let line = [mini[0] + p, bar[3] + p, mini[2] - m.gap * d, bar[3] + p + line_h];
                let sink = self.sink();
                if let Some(col) = chip.color {
                    sink.push(Prim::Fill { rect: bar, radius: bar_h / 2.0, corner: 1.0, color: fade(col, m.title.opacity * opacity) });
                }
                sink.push(Prim::Fill { rect: line, radius: line_h / 2.0, corner: 1.0, color: fade(m.lead.color.0, m.opacity * opacity) });
            }
            let tail = if removable { gap + looks.x.size[0] * d + pad } else { pad * 2.0 };
            let (title, dim) = self.theme.shown_title(chip.title);
            let text = [mini[2] + gap, r[1], r[2] - tail, r[3]];
            self.draw_text(text, 0.0, title, &c.title, c.opacity * dim * opacity, Align::Start);
            if removable {
                let (xw, xh) = (looks.x.size[0] * d, looks.x.size[1] * d);
                let xy = (r[1] + r[3] - xh) / 2.0;
                self.icon_button_as(id.child(i).part("x"), [r[2] - pad - xw, xy, r[2] - pad, xy + xh], Icon::Close, "chat_chip_x", Flags::default());
            }
        }
        if let Some((n, r)) = lay.more {
            let r = at(&r);
            self.draw_box(id.part("more"), r, &style);
            self.draw_text(r, 0.0, &format!("+{n}"), &c.title, c.opacity * opacity, Align::Center);
        }
    }
}

/// 排一排：width 是可用宽（逻辑像素）；end = 每行靠右（发出去的）；removable = 每枚留出 × 的位置；
/// lead = 第一行开头先让出多宽（输入框上方那排最前面是星芒片，star_chip.rs），0 = 不让。
#[allow(clippy::too_many_arguments)]
pub fn chips_layout(looks: &ChipLooks, theme: &kb_theme::Theme, width: f32, chips: &[Chip], removable: bool, end: bool, lead: f32, m: &mut dyn Measure) -> ChipsLayout {
    let c = &looks.chip;
    let (pad, gap, h) = (c.padding, c.band, c.size[1]);
    let tail = if removable { gap + looks.x.size[0] + pad } else { pad * 2.0 };
    let head = pad + looks.mini.size[0] + gap;
    let text_w = |t: &str, m: &mut dyn Measure| fit(m, &theme.global.font, &c.title, t, 1.0);
    let widths: Vec<f32> = chips.iter().map(|ch| (head + text_w(theme.shown_title(ch.title).0, m) + tail).min(c.size[0])).collect();
    let max_rows = looks.rows.size[0].max(1.0) as usize;
    let (sx, sy) = (looks.rows.padding, looks.rows.band);
    // 前 k 枚（k < 总数时再加一枚"+N"）排成的行：每枚的（行号, 宽）→ 矩形；行数超了就少放一枚再试。
    let place = |ws: &[f32]| -> (Vec<Rect>, usize) {
        let start = if lead > 0.0 { lead + sx } else { 0.0 };
        let (mut rows, mut x): (Vec<Vec<f32>>, f32) = (vec![vec![]], start);
        for &w in ws {
            if x > 0.0 && x + w > width {
                rows.push(vec![]);
                x = 0.0;
            }
            rows.last_mut().expect("至少一行").push(w);
            x += w + sx;
        }
        let mut out = Vec::new();
        for (r, row) in rows.iter().enumerate() {
            let used: f32 = row.iter().sum::<f32>() + sx * (row.len() as f32 - 1.0);
            let mut x = if end { (width - used).max(0.0) } else if r == 0 { start } else { 0.0 };
            let y = r as f32 * (h + sy);
            for &w in row {
                out.push([x, y, x + w, y + h]);
                x += w + sx;
            }
        }
        (out, rows.len())
    };
    let more_w = |n: usize, m: &mut dyn Measure| text_w(&format!("+{n}"), m) + pad * 2.0;
    let mut k = chips.len();
    loop {
        let rest = chips.len() - k;
        let mut ws = widths[..k].to_vec();
        if rest > 0 {
            ws.push(more_w(rest, m));
        }
        let (mut rects, rows) = place(&ws);
        if rows <= max_rows || k == 0 {
            let more = (rest > 0).then(|| (rest, rects.pop().expect("多一枚 +N")));
            let h = rects.iter().chain(more.iter().map(|(_, r)| r)).map(|r| r[3]).fold(0.0_f32, f32::max);
            return ChipsLayout { rects, more, rows, h };
        }
        k -= 1;
    }
}
