//! 白板左下角的一排手绘工具（kb-ui 画）：选择、画笔、荧光笔、橡皮擦、套索。很安静：一块淡底、五个图标按钮，
//! 选中的那个亮着。只摆控件、把点了什么变成工具；手势在 sketch.rs。

use kb_scene::{draw::Rect, ui::InkTool};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, UiState, id::Id as UiId};

const TOOLS: [(InkTool, Icon, &str); 5] =
    [(InkTool::Select, Icon::Pointer, "select"), (InkTool::Pen, Icon::Pen, "pen"), (InkTool::Highlighter, Icon::Marker, "highlighter"), (InkTool::Eraser, Icon::Eraser, "eraser"), (InkTool::Lasso, Icon::Lasso, "lasso")];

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

    /// left：白板区域的左边（聊天栏右边），win：窗口大小，d：dpr。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, left: f32, win: [f32; 2], d: f32, tool: InkTool) {
        let pad = theme.ui_style("ink_bar", &[]).padding * d;
        let btn = ui.size("icon_button").map(|v| v * d);
        let w = btn[0] * TOOLS.len() as f32 + pad * (TOOLS.len() + 1) as f32;
        let r = [left + pad, win[1] - pad * 3.0 - btn[1], left + pad + w, win[1] - pad];
        ui.surface(id("bg"), r, "ink_bar");
        for (k, (t, icon, name)) in TOOLS.iter().enumerate() {
            let x = r[0] + pad + k as f32 * (btn[0] + pad);
            let b = [x, r[1] + pad, x + btn[0], r[1] + pad + btn[1]];
            ui.icon_button(id(name), b, *icon, Flags { selected: *t == tool, disabled: false });
        }
        self.hit = Some(r);
    }

    /// 这一帧点了哪个工具。
    pub fn picked(&self, events: &[Event]) -> Option<InkTool> {
        events.iter().find_map(|e| match *e {
            Event::Clicked(i) => TOOLS.iter().find(|(_, _, n)| i == id(n)).map(|(t, _, _)| *t),
            _ => None,
        })
    }
}
