//! 白板底部居中的一排工具（kb-ui 画）：新建卡片，隔一点，再是手绘工具：选择、画笔、荧光笔、橡皮擦、套索。
//! 很安静：一块淡底、几个图标按钮，选中的工具亮着。只摆控件、把点了什么变成意图；手势在 sketch.rs，建卡走 ops.rs。

use kb_scene::{draw::Rect, ui::InkTool};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, UiState, id::Id as UiId};

const TOOLS: [(InkTool, Icon, &str); 5] =
    [(InkTool::Select, Icon::Pointer, "select"), (InkTool::Pen, Icon::Pen, "pen"), (InkTool::Highlighter, Icon::Marker, "highlighter"), (InkTool::Eraser, Icon::Eraser, "eraser"), (InkTool::Lasso, Icon::Lasso, "lasso")];

pub enum Intent {
    Tool(InkTool),
    /// 在白板露出来的中间建一张卡。
    NewCard,
}

#[derive(Default)]
pub struct InkBar {
    pub ui: UiState,
    /// 上一帧占的地方：落在这里的鼠标不给白板。
    hit: Option<Rect>,
}

fn id(name: &str) -> UiId {
    UiId::new("ink_bar").part(name)
}

impl InkBar {
    pub fn over(&self, p: [f64; 2]) -> bool {
        let p = [p[0] as f32, p[1] as f32];
        self.hit.is_some_and(|r| p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3])
    }

    /// left：白板区域的左边（聊天栏右边），win：窗口大小，d：dpr。整排在白板露出来的部分里水平居中。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, left: f32, win: [f32; 2], d: f32, tool: InkTool) {
        let pad = theme.ui_style("ink_bar", &[]).padding * d;
        let btn = ui.size("icon_button").map(|v| v * d);
        // 新建卡片和手绘工具之间多空半个按钮宽，分成两组。
        let split = btn[0] / 2.0;
        let n = TOOLS.len() + 1;
        let w = btn[0] * n as f32 + pad * (n + 1) as f32 + split;
        let x0 = (left + win[0] - w) / 2.0;
        let r = [x0, win[1] - pad * 3.0 - btn[1], x0 + w, win[1] - pad];
        ui.surface(id("bg"), r, "ink_bar");
        let at = |k: usize| {
            let x = r[0] + pad + k as f32 * (btn[0] + pad) + if k > 0 { split } else { 0.0 };
            [x, r[1] + pad, x + btn[0], r[1] + pad + btn[1]]
        };
        ui.icon_button(id("new_card"), at(0), Icon::NewCard, Flags::default());
        for (k, (t, icon, name)) in TOOLS.iter().enumerate() {
            ui.icon_button(id(name), at(k + 1), *icon, Flags { selected: *t == tool, disabled: false });
        }
        self.hit = Some(r);
    }

    /// 这一帧点了什么。
    pub fn handle(&self, events: &[Event]) -> Option<Intent> {
        events.iter().find_map(|e| match *e {
            Event::Clicked(i) if i == id("new_card") => Some(Intent::NewCard),
            Event::Clicked(i) => TOOLS.iter().find(|(_, _, n)| i == id(n)).map(|(t, _, _)| Intent::Tool(*t)),
            _ => None,
        })
    }
}
