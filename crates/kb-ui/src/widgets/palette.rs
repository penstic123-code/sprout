//! 调色板：一格格色块排成网格（调用方给颜色和列数），下面一排最近用过的颜色，再下面一块自选色：
//! 饱和度 / 明度方块 + 一条色相带（HSV，最常见、最好拖）。颜色、选中哪格、自选色的 HSV 都由调用方持有。
//! 点色格发 Picked(id, k)（k 先数网格，再数最近用色）；拖方块发 Slid(id.part("sv"), [饱和度, 1 - 明度])，
//! 拖色相带发 Slid(id.part("hue"), [色相, _])。画笔小纸用它选墨色，浮条给卡 / 区域选色也用它（B4b）。
//! 样子：色格 [ui.palette_cell]（选中描一圈墨线）、间距 [ui.palette] padding、方块 [ui.palette_sv]、色相带 [ui.palette_hue]、
//! 方块和色相带上的小圈 [ui.palette_mark]。方块和色相带的渐变是 HSV 本身的颜色（hsv_rgb 算出来），不是主题色。

use kb_scene::draw::{Color, Paint, Point, Prim, Rect};

use crate::{Event, Flags, Id, geom, ui::Ui};

pub struct Palette<'a> {
    pub cells: &'a [Color],
    pub cols: usize,
    pub recent: &'a [Color],
    /// 选中的格（网格和最近用色一起数）；没有就是 None。
    pub selected: Option<usize>,
    /// 自选色此刻的 HSV（0–1）；None = 不出自选那块。
    pub custom: Option<[f32; 3]>,
}

/// 色相带分几段：每段一条两色的线性渐变，六段正好走过红黄绿青蓝紫的六个角。
const HUE_STEPS: usize = 6;

/// HSV（都在 0–1）→ sRGB。
pub fn hsv_rgb([h, s, v]: [f32; 3]) -> [f32; 3] {
    let f = |n: f32| {
        let k = (n + h.rem_euclid(1.0) * 6.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    };
    [f(5.0), f(3.0), f(1.0)]
}

/// sRGB → HSV（都在 0–1）；灰色的色相记 0。
pub fn rgb_hsv([r, g, b]: [f32; 3]) -> [f32; 3] {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    let h = if d <= 0.0 {
        0.0
    } else if max == r {
        ((g - b) / d).rem_euclid(6.0) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };
    [h, if max > 0.0 { d / max } else { 0.0 }, max]
}

/// sRGB（0–1）→ "#rrggbb"：自选色存进样式覆盖、画笔设置的写法。
pub fn rgb_hex([r, g, b]: [f32; 3]) -> String {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", byte(r), byte(g), byte(b))
}

fn rgba([r, g, b]: [f32; 3], a: f32) -> Color {
    [r, g, b, a]
}

impl Ui<'_> {
    /// 调色板占多大（物理像素）：调用方先量再摆。
    pub fn palette_size(&self, p: &Palette) -> [f32; 2] {
        let (cell, gap) = (self.size("palette_cell"), self.theme.ui_style("palette", &[]).padding * self.dpr);
        let rows = p.cells.len().div_ceil(p.cols.max(1));
        let w = p.cols as f32 * (cell[0] + gap) - gap;
        let mut h = rows as f32 * (cell[1] + gap) - gap;
        if !p.recent.is_empty() {
            h += gap * 2.0 + cell[1];
        }
        if p.custom.is_some() {
            h += gap * 2.0 + self.size("palette_sv")[1] + gap + self.size("palette_hue")[1];
        }
        [w.max(0.0), h.max(0.0)]
    }

    /// 网格里第 k 格的矩形（`palette` 摆格子用的同一份位置；调用方拿它判断指针指着哪一格，做悬停预览）。
    pub fn palette_cell_rect(&self, origin: Point, cols: usize, k: usize) -> Rect {
        let (cell, gap) = (self.size("palette_cell"), self.theme.ui_style("palette", &[]).padding * self.dpr);
        let cols = cols.max(1);
        let (x, y) = (origin[0] + (k % cols) as f32 * (cell[0] + gap), origin[1] + (k / cols) as f32 * (cell[1] + gap));
        [x, y, x + cell[0], y + cell[1]]
    }

    /// 在 origin（左上角）摆调色板。
    pub fn palette(&mut self, id: Id, origin: Point, p: &Palette) {
        let (cell, gap) = (self.size("palette_cell"), self.theme.ui_style("palette", &[]).padding * self.dpr);
        let cols = p.cols.max(1);
        let w = cols as f32 * (cell[0] + gap) - gap;
        let at = |row: f32, col: usize| {
            let (x, y) = (origin[0] + col as f32 * (cell[0] + gap), origin[1] + row);
            [x, y, x + cell[0], y + cell[1]]
        };
        for (k, c) in p.cells.iter().enumerate() {
            self.palette_cell(id, k, self.palette_cell_rect(origin, cols, k), *c, p.selected == Some(k));
        }
        let mut y = p.cells.len().div_ceil(cols) as f32 * (cell[1] + gap) - gap;
        if !p.recent.is_empty() {
            y += gap * 2.0;
            for (k, c) in p.recent.iter().enumerate().take(cols) {
                let n = p.cells.len() + k;
                self.palette_cell(id, n, at(y, k), *c, p.selected == Some(n));
            }
            y += cell[1];
        }
        let Some(hsv) = p.custom else { return };
        y += gap * 2.0;
        let sv_h = self.size("palette_sv")[1];
        let sv = [origin[0], origin[1] + y, origin[0] + w, origin[1] + y + sv_h];
        let hue_r = [origin[0], sv[3] + gap, origin[0] + w, sv[3] + gap + self.size("palette_hue")[1]];
        self.palette_sv(id.part("sv"), sv, hsv);
        self.palette_hue(id.part("hue"), hue_r, hsv[0]);
    }

    fn palette_cell(&mut self, id: Id, k: usize, rect: Rect, color: Color, selected: bool) {
        let cid = id.part("cell").part(&k.to_string());
        let (r, drawn, s) = self.pressable(cid, rect, "palette_cell", Flags { selected, disabled: false });
        let inner = geom::inset(drawn, s.padding * self.dpr);
        let radius = (s.radius * self.dpr).min(geom::width(inner) / 2.0);
        self.sink().push(Prim::Fill { rect: inner, radius, corner: s.corner, color });
        if r.clicked {
            self.emit(Event::Picked(id, k));
        }
    }

    /// 饱和度（横）/ 明度（竖，上亮下暗）方块：底是这个色相的纯色，上面横着铺一层白→透明，再竖着铺一层透明→黑。
    fn palette_sv(&mut self, id: Id, rect: Rect, [h, s, v]: [f32; 3]) {
        let grab = self.size("palette_mark")[0] / 2.0;
        let (_, at) = self.drag_grab(id, rect, grab, true);
        let st = self.theme.ui_style("palette_sv", &[]);
        let radius = st.radius * self.dpr;
        let white = hsv_rgb([h, 0.0, 1.0]);
        let black = hsv_rgb([h, 0.0, 0.0]);
        self.clipped(rect, radius, |ui| {
            let ring = vec![[rect[0], rect[1]], [rect[2], rect[1]], [rect[2], rect[3]], [rect[0], rect[3]]];
            let out = ui.sink();
            out.push(Prim::Fill { rect, radius: 0.0, corner: 1.0, color: rgba(hsv_rgb([h, 1.0, 1.0]), 1.0) });
            let (l, r, t, b) = ([rect[0], rect[1]], [rect[2], rect[1]], [rect[0], rect[1]], [rect[0], rect[3]]);
            out.push(Prim::Area { rings: vec![ring.clone()], paint: Paint::Linear { from: l, to: r, stops: [(0.0, rgba(white, 1.0)), (1.0, rgba(white, 0.0))] } });
            out.push(Prim::Area { rings: vec![ring], paint: Paint::Linear { from: t, to: b, stops: [(0.0, rgba(black, 0.0)), (1.0, rgba(black, 1.0))] } });
        });
        let [sx, sy] = at.unwrap_or([s, 1.0 - v]);
        self.palette_mark(id, [rect[0] + sx * geom::width(rect), rect[1] + sy * geom::height(rect)]);
    }

    /// 一整条色相的渐变（色相带和"自选色"入口钮共用）。
    fn hue_strip(&mut self, rect: Rect, radius: f32) {
        let seg = geom::width(rect) / HUE_STEPS as f32;
        self.clipped(rect, radius, |ui| {
            for k in 0..HUE_STEPS {
                let (x0, x1) = (rect[0] + k as f32 * seg, rect[0] + (k + 1) as f32 * seg);
                let c = |i: usize| rgba(hsv_rgb([i as f32 / HUE_STEPS as f32, 1.0, 1.0]), 1.0);
                // 每段往右多铺半个像素，段和段之间不露缝。
                let ring = vec![[x0, rect[1]], [x1 + 0.5, rect[1]], [x1 + 0.5, rect[3]], [x0, rect[3]]];
                ui.sink().push(Prim::Area { rings: vec![ring], paint: Paint::Linear { from: [x0, rect[1]], to: [x1, rect[1]], stops: [(0.0, c(k)), (1.0, c(k + 1))] } });
            }
        });
    }

    /// "自选色"入口：一颗胶囊钮（外观取 part），里面是一条色相渐变；点了发 Clicked(id)，由调用方展开调色板。
    pub fn hue_button(&mut self, id: Id, rect: Rect, part: &str, flags: Flags) {
        let (r, drawn, s) = self.pressable(id, rect, part, flags);
        let inner = geom::inset(drawn, s.padding * self.dpr * 2.0);
        self.hue_strip(inner, geom::height(inner) / 2.0);
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 色相带：分 HUE_STEPS 段，每段从这一角的纯色渐变到下一角。
    fn palette_hue(&mut self, id: Id, rect: Rect, h: f32) {
        let grab = self.size("palette_mark")[0] / 2.0;
        let (_, at) = self.drag_grab(id, rect, grab, true);
        let radius = self.theme.ui_style("palette_hue", &[]).radius * self.dpr;
        self.hue_strip(rect, radius);
        let x = rect[0] + at.map_or(h, |p| p[0]) * geom::width(rect);
        self.palette_mark(id, [x, geom::centre(rect)[1]]);
    }

    /// 方块、色相带上的小圈：[ui.palette_mark] 一个胶囊圆角的空心框（size 是直径、stroke 是线），和别的框一样经 draw_box 画。
    fn palette_mark(&mut self, id: Id, c: Point) {
        let s = self.look("palette_mark", 0);
        let r = s.size[0] * self.dpr / 2.0;
        self.draw_box(id.part("mark"), [c[0] - r, c[1] - r, c[0] + r, c[1] + r], &s);
    }
}
