//! 白板底部居中的一排工具（kb-ui 画）：新建卡片，隔一点，再是手绘工具：选择、画笔、贴纸、橡皮擦、套索。
//! 画笔、贴纸按钮的图标是当前选中的那一种（主题里自带的折线）；已选中时再点一次，上方弹出一小块：一排画笔（或贴纸）、一排色点。
//! 很安静，没有文字。只摆控件、把点了什么变成意图；手势在 sketch.rs，建卡走 ops.rs。

use kb_scene::{
    draw::{Point, Rect},
    ui::InkTool,
};
use kb_theme::{Deco, Theme};
use kb_ui::{Event, Flags, Icon, Ui, UiState, id::Id as UiId};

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
}

#[derive(Default)]
pub struct InkBar {
    pub ui: UiState,
    /// 上一帧占的地方（含弹出块）：落在这里的鼠标不给白板。
    pub hit: Vec<Rect>,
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

impl InkBar {
    pub fn over(&self, p: [f64; 2]) -> bool {
        let p = [p[0] as f32, p[1] as f32];
        self.hit.iter().any(|r| p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3])
    }

    /// left：白板区域的左边（聊天栏右边），win：窗口大小，d：dpr。整排在白板露出来的部分里水平居中。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, left: f32, win: [f32; 2], d: f32, sk: &Sketcher) {
        let pad = theme.ui_style("ink_bar", &[]).padding * d;
        let btn = ui.size("icon_button").map(|v| v * d);
        // 新建卡片和手绘工具之间多空半个按钮宽，分成两组。
        let split = btn[0] / 2.0;
        let n = 6;
        let w = btn[0] * n as f32 + pad * (n + 1) as f32 + split;
        let x0 = (left + win[0] - w) / 2.0;
        let r = [x0, win[1] - pad * 3.0 - btn[1], x0 + w, win[1] - pad];
        ui.surface(id("bg"), r, "ink_bar");
        let at = |k: usize| {
            let x = r[0] + pad + k as f32 * (btn[0] + pad) + if k > 0 { split } else { 0.0 };
            [x, r[1] + pad, x + btn[0], r[1] + pad + btn[1]]
        };
        let on = |t: InkTool| Flags { selected: sk.tool == t, disabled: false };
        ui.icon_button(id("new_card"), at(0), Icon::NewCard, Flags::default());
        ui.icon_button(id("select"), at(1), Icon::Pointer, on(InkTool::Select));
        let empty = Vec::new();
        let brush_icon = theme.brush.get(&sk.brush).map_or(&empty, |b| &b.icon);
        ui.glyph_button(id("brush"), at(2), brush_icon, on(InkTool::Brush));
        ui.glyph_button(id("deco"), at(3), &theme.deco.get(&sk.deco).map(deco_icon).unwrap_or_default(), on(InkTool::Deco));
        ui.icon_button(id("eraser"), at(4), Icon::Eraser, on(InkTool::Eraser));
        ui.icon_button(id("lasso"), at(5), Icon::Lasso, on(InkTool::Lasso));
        self.hit = vec![r];
        if let Some(t) = self.open.filter(|t| *t == sk.tool) {
            self.popover(ui, theme, r, btn, pad, t, sk);
        }
    }

    /// 弹出块：上一排画笔（或贴纸），下一排色点，压在工具条上方、居中。
    #[allow(clippy::too_many_arguments)]
    fn popover(&mut self, ui: &mut Ui, theme: &Theme, bar: Rect, btn: [f32; 2], pad: f32, t: InkTool, sk: &Sketcher) {
        let st = &theme.stroke;
        let items = if t == InkTool::Brush { &st.brushes } else { &st.decos };
        let cols = items.len().max(st.colors.len());
        let w = btn[0] * cols as f32 + pad * (cols + 1) as f32;
        let h = btn[1] * 2.0 + pad * 3.0;
        let x0 = (bar[0] + bar[2] - w) / 2.0;
        let r = [x0, bar[1] - pad - h, x0 + w, bar[1] - pad];
        ui.surface(id("pop"), r, "ink_bar");
        let cell = |row: usize, k: usize, n: usize| {
            let x = r[0] + pad + (cols - n) as f32 * (btn[0] + pad) / 2.0 + k as f32 * (btn[0] + pad);
            let y = r[1] + pad + row as f32 * (btn[1] + pad);
            [x, y, x + btn[0], y + btn[1]]
        };
        for (k, name) in items.iter().enumerate() {
            let flags = Flags { selected: name == if t == InkTool::Brush { &sk.brush } else { &sk.deco }, disabled: false };
            let icon = if t == InkTool::Brush { theme.brush.get(name).map(|b| b.icon.clone()) } else { theme.deco.get(name).map(deco_icon) };
            ui.glyph_button(id(&format!("item:{name}")), cell(0, k, items.len()), &icon.unwrap_or_default(), flags);
        }
        for (k, name) in st.colors.iter().enumerate() {
            // "ink" 是画笔自己的颜色，色点用当前画笔的颜色画。
            let c = theme.palette.get(name).map(|p| p.line).or_else(|| theme.brush.get(&sk.brush).map(|b| b.color)).unwrap_or_default();
            let picked = sk.color.as_deref().unwrap_or("ink") == name;
            ui.swatch(id(&format!("color:{name}")), cell(1, k, st.colors.len()), c.0, Flags { selected: picked, disabled: false });
        }
        self.hit.push(r);
    }

    /// 这一帧点了什么。点已经选中的画笔、贴纸按钮开关弹出块。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, sk: &Sketcher) -> Option<Intent> {
        events.iter().find_map(|e| {
            let Event::Clicked(i) = *e else { return None };
            if i == id("new_card") {
                return Some(Intent::NewCard);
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
