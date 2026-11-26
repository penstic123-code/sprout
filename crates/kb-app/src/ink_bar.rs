//! 白板底部居中的一排工具（kb-ui 画）：新建卡片、自由文字，隔一点，再是手绘工具：选择、画笔、贴纸、橡皮擦、套索。
//! 画笔按钮画的是当前画笔自己的一小段样条（带当前颜色、粗细、透明度），贴纸按钮是当前贴纸的折线；
//! 画笔、贴纸、橡皮擦已选中时再点一次，上方弹出一张浮起的小纸（ink_pop.rs）。
//! 很安静，没有文字。只摆控件、把点了什么变成意图；手势在 sketch.rs，建卡走 ops.rs。

use kb_scene::{draw::Rect, ui::InkTool};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, id::Id as UiId};

use crate::ink_pop::{InkPop, deco_icon, sample};
use crate::sketch::Sketcher;

/// 点了不弹小纸的工具。
const PLAIN: [(InkTool, &str); 2] = [(InkTool::Select, "select"), (InkTool::Lasso, "lasso")];
/// 已选中时再点一次弹出小纸的工具。
const POPS: [(InkTool, &str); 3] = [(InkTool::Brush, "brush"), (InkTool::Deco, "deco"), (InkTool::Eraser, "eraser")];

pub enum Intent {
    Tool(InkTool),
    Brush(String),
    Deco(String),
    /// 色板名或 "#rrggbb"；None = 画笔自己的颜色。第二个为真 = 选定了（拖自选色时拖动中为假，松手为真，记进最近用色）。
    Color(Option<String>, bool),
    /// 当前画笔的粗细倍数、透明度倍数，橡皮擦半径（逻辑像素）；第二个为真 = 松手，存进设置。
    Size(f32, bool),
    Alpha(f32, bool),
    Eraser(f32, bool),
    /// 换成第几支收藏的笔；把当前这支收藏起来；删掉第几支。
    Favorite(usize),
    AddFavorite,
    Unfavorite(usize),
    /// 在白板露出来的中间建一张卡。
    NewCard,
    /// 在白板露出来的中间放一段自由文字。
    NewText,
}

#[derive(Default)]
pub struct InkBar {
    /// 弹出块开着：画笔、贴纸或橡皮擦的。
    open: Option<InkTool>,
    pop: InkPop,
}

fn id(name: &str) -> UiId {
    UiId::new("ink_bar").part(name)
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

    /// 截图用：小纸里的调色板展开。
    pub fn expand(&mut self, theme: &Theme, sk: &Sketcher) {
        self.pop.expand(theme, sk);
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
        let brush = sample(theme, &sk.brush, sk.color.as_deref(), sk.pen.size(&sk.brush, theme), sk.pen.alpha(&sk.brush, theme), sample_box, d, 0);
        ui.stroke_button(id("brush"), at(3), "icon_button", brush, on(InkTool::Brush));
        ui.glyph_button(id("deco"), at(4), &theme.deco.get(&sk.deco).map(deco_icon).unwrap_or_default(), on(InkTool::Deco));
        ui.icon_button(id("eraser"), at(5), Icon::Eraser, on(InkTool::Eraser));
        ui.icon_button(id("lasso"), at(6), Icon::Lasso, on(InkTool::Lasso));
        ui.claim(r);
        if let Some(t) = self.open.filter(|t| *t == sk.tool) {
            self.pop.frame(ui, theme, r, d, t, sk);
        }
    }

    /// 这一帧点了什么。点已经选中的画笔、贴纸、橡皮擦按钮开关弹出块；小纸里的事交给 ink_pop。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, sk: &Sketcher) -> Option<Intent> {
        events.iter().find_map(|e| {
            if let Event::Clicked(i) = *e {
                if i == id("new_card") {
                    return Some(Intent::NewCard);
                }
                if i == id("new_text") {
                    return Some(Intent::NewText);
                }
                if let Some((t, _)) = POPS.iter().find(|(_, n)| i == id(n)) {
                    self.open = if sk.tool == *t && self.open != Some(*t) { Some(*t) } else { None };
                    self.pop.close();
                    return Some(Intent::Tool(*t));
                }
                if let Some((t, _)) = PLAIN.iter().find(|(_, n)| i == id(n)) {
                    self.open = None;
                    return Some(Intent::Tool(*t));
                }
            }
            self.open.and_then(|t| self.pop.handle(e, theme, t, sk))
        })
    }
}
