//! 白板底部居中的一排工具（kb-ui 画）：新建卡片、自由文字，隔一点，再是手绘工具：选择、画笔、贴纸、橡皮擦、套索。
//! 画笔按钮画的是当前画笔自己的一小段样条，贴纸按钮是当前贴纸的折线；已选中时再点一次，上方弹出一张浮起的小纸：一排画笔样条（或贴纸）、一排色点。
//! 很安静，没有文字。只摆控件、把点了什么变成意图；手势在 sketch.rs，建卡走 ops.rs。

use kb_scene::{
    draw::{Point, Prim, Rect},
    pencil,
    ui::InkTool,
};
use kb_theme::{Deco, Theme};
use kb_ui::{Event, Flags, Icon, Ui, id::Id as UiId};

use crate::sketch::Sketcher;

/// 固定图标的工具（画笔、贴纸的图标来自主题）。
const PLAIN: [(InkTool, Icon, &str); 3] = [(InkTool::Select, Icon::Pointer, "select"), (InkTool::Eraser, Icon::Eraser, "eraser"), (InkTool::Lasso, Icon::Lasso, "lasso")];

pub enum Intent {
    Tool(InkTool),
    Brush(String),
    Deco(String),
    /// 色板名；None = 画笔自己的颜色。
    Color(Option<String>),
    /// 在白板露出来的中间建一张卡。
    NewCard,
    /// 在白板露出来的中间放一段自由文字。
    NewText,
}

#[derive(Default)]
pub struct InkBar {
    /// 弹出块开着：画笔或贴纸的。
    open: Option<InkTool>,
}

fn id(name: &str) -> UiId {
    UiId::new("ink_bar").part(name)
}

/// 贴纸配方的折线换成图标方块里的（y 从 -0.5–0.5 乘 aspect 移到 0–1）。
fn deco_icon(d: &Deco) -> Vec<Vec<Point>> {
    d.fills.iter().chain(&d.lines).map(|l| l.iter().map(|p| [p[0], 0.5 + p[1] * d.aspect]).collect()).collect()
}

/// 一种画笔的样条图元：用它自己的配方画，颜色取选中的色板（没选就是画笔自己的墨色），透明度乘配方的 alpha。
fn sample(theme: &Theme, brush: &str, color: Option<&str>, r: Rect, d: f32, seed: u64) -> Vec<Prim> {
    let mut out = Vec::new();
    if let Some(b) = theme.brush.get(brush) {
        let [cr, cg, cb, ca] = color.and_then(|c| theme.palette.get(c)).and_then(|p| p.get("line")).unwrap_or(b.color).0;
        pencil::sample(&mut out, r, b, [cr, cg, cb, ca * b.alpha], d, seed);
    }
    out
}

/// 在格子正中取一个 size 大的盒子。
fn centered(cell: Rect, size: [f32; 2]) -> Rect {
    let (cx, cy) = ((cell[0] + cell[2]) / 2.0, (cell[1] + cell[3]) / 2.0);
    [cx - size[0] / 2.0, cy - size[1] / 2.0, cx + size[0] / 2.0, cy + size[1] / 2.0]
}

impl InkBar {
    /// 开着哪个弹出块（截图用）。
    pub fn open(&mut self, t: InkTool) {
        self.open = Some(t);
    }

    /// left：白板区域的左边（聊天栏右边），win：窗口大小，d：dpr。整排在白板露出来的部分里水平居中；占的地方（含弹出块）登记进命中表。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, left: f32, win: [f32; 2], d: f32, sk: &Sketcher) {
        let pad = theme.ui_style("ink_bar", &[]).padding * d;
        let btn = ui.size("icon_button");
        // 建东西的两个（卡片、文字）和手绘工具之间多空半个按钮宽，分成两组。
        let split = btn[0] / 2.0;
        let n = 7;
        let w = btn[0] * n as f32 + pad * (n + 1) as f32 + split;
        let x0 = (left + win[0] - w) / 2.0;
        let r = [x0, win[1] - pad * 3.0 - btn[1], x0 + w, win[1] - pad];
        ui.surface(id("bg"), r, "ink_bar");
        let at = |k: usize| {
            let x = r[0] + pad + k as f32 * (btn[0] + pad) + if k > 1 { split } else { 0.0 };
            [x, r[1] + pad, x + btn[0], r[1] + pad + btn[1]]
        };
        let on = |t: InkTool| Flags { selected: sk.tool == t, disabled: false };
        ui.icon_button(id("new_card"), at(0), Icon::NewCard, Flags::default());
        ui.icon_button(id("new_text"), at(1), Icon::Text, Flags::default());
        ui.icon_button(id("select"), at(2), Icon::Pointer, on(InkTool::Select));
        let sample_box = centered(at(3), ui.size("icon"));
        ui.stroke_button(id("brush"), at(3), "icon_button", sample(theme, &sk.brush, sk.color.as_deref(), sample_box, d, 0), on(InkTool::Brush));
        ui.glyph_button(id("deco"), at(4), &theme.deco.get(&sk.deco).map(deco_icon).unwrap_or_default(), on(InkTool::Deco));
        ui.icon_button(id("eraser"), at(5), Icon::Eraser, on(InkTool::Eraser));
        ui.icon_button(id("lasso"), at(6), Icon::Lasso, on(InkTool::Lasso));
        ui.claim(r);
        if let Some(t) = self.open.filter(|t| *t == sk.tool) {
            self.popover(ui, theme, r, btn, d, t, sk);
        }
    }

    /// 弹出块：一张浮起的纸，上一排画笔样条（或贴纸），下一排色点，压在工具条上方、居中。
    /// 当前画笔下一条短墨线，当前色点外一圈墨线（样子在 [ui.ink_pick] / [ui.ink_dot]）。
    #[allow(clippy::too_many_arguments)]
    fn popover(&mut self, ui: &mut Ui, theme: &Theme, bar: Rect, btn: [f32; 2], d: f32, t: InkTool, sk: &Sketcher) {
        let st = &theme.stroke;
        let pad = theme.ui_style("ink_pop", &[]).padding * d;
        let brushes = t == InkTool::Brush;
        let items = if brushes { &st.brushes } else { &st.decos };
        // 两排各自的格子大小：画笔样条格比按钮宽，贴纸和色点都是按钮大小。
        let top = if brushes { ui.size("ink_pick") } else { btn };
        let row_w = |n: usize, c: [f32; 2]| c[0] * n as f32 + pad * n.saturating_sub(1) as f32;
        let w = row_w(items.len(), top).max(row_w(st.colors.len(), btn)) + pad * 2.0;
        let h = top[1] + btn[1] + pad * 3.0;
        let x0 = (bar[0] + bar[2] - w) / 2.0;
        let r = [x0, bar[1] - pad - h, x0 + w, bar[1] - pad];
        ui.surface(id("pop"), r, "ink_pop");
        // 第 k 个格子（共 n 个，格子大小 c），整排在纸上居中。
        let cell = |y: f32, k: usize, n: usize, c: [f32; 2]| {
            let x = r[0] + (w - row_w(n, c)) / 2.0 + k as f32 * (c[0] + pad);
            [x, y, x + c[0], y + c[1]]
        };
        let inset = theme.ui_style("ink_pick", &[]).padding * d;
        for (k, name) in items.iter().enumerate() {
            let c = cell(r[1] + pad, k, items.len(), top);
            let cur = if brushes { &sk.brush } else { &sk.deco };
            let flags = Flags { selected: name == cur, disabled: false };
            if brushes {
                let b = [c[0] + inset, c[1] + inset, c[2] - inset, c[3] - inset];
                ui.stroke_button(id(&format!("item:{name}")), c, "ink_pick", sample(theme, name, sk.color.as_deref(), b, d, k as u64), flags);
            } else {
                ui.glyph_button(id(&format!("item:{name}")), c, &theme.deco.get(name).map(deco_icon).unwrap_or_default(), flags);
            }
        }
        for (k, name) in st.colors.iter().enumerate() {
            // "ink" 是画笔自己的颜色，色点用当前画笔的颜色画。
            let c = theme.palette.get(name).and_then(|p| p.get("line")).or_else(|| theme.brush.get(&sk.brush).map(|b| b.color)).unwrap_or_default();
            let picked = sk.color.as_deref().unwrap_or("ink") == name;
            ui.swatch(id(&format!("color:{name}")), cell(r[1] + pad * 2.0 + top[1], k, st.colors.len(), btn), c.0, Flags { selected: picked, disabled: false });
        }
        ui.claim(r);
    }

    /// 这一帧点了什么。点已经选中的画笔、贴纸按钮开关弹出块。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, sk: &Sketcher) -> Option<Intent> {
        events.iter().find_map(|e| {
            let Event::Clicked(i) = *e else { return None };
            if i == id("new_card") {
                return Some(Intent::NewCard);
            }
            if i == id("new_text") {
                return Some(Intent::NewText);
            }
            for (t, name) in [(InkTool::Brush, "brush"), (InkTool::Deco, "deco")] {
                if i == id(name) {
                    self.open = if sk.tool == t && self.open != Some(t) { Some(t) } else { None };
                    return Some(Intent::Tool(t));
                }
            }
            if let Some((t, _, _)) = PLAIN.iter().find(|(_, _, n)| i == id(n)) {
                self.open = None;
                return Some(Intent::Tool(*t));
            }
            let st = &theme.stroke;
            if let Some(b) = st.brushes.iter().find(|b| i == id(&format!("item:{b}"))).filter(|_| self.open == Some(InkTool::Brush)) {
                return Some(Intent::Brush(b.clone()));
            }
            if let Some(d) = st.decos.iter().find(|d| i == id(&format!("item:{d}"))).filter(|_| self.open == Some(InkTool::Deco)) {
                return Some(Intent::Deco(d.clone()));
            }
            st.colors.iter().find(|c| i == id(&format!("color:{c}"))).map(|c| Intent::Color(Some(c.clone()).filter(|c| c != "ink")))
        })
    }
}
