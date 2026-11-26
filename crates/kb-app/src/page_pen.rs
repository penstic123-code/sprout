//! 沉浸编辑页的画笔条（design/editor.md「编辑页」画笔工具条、ink.md「工具条」）：纸下居中一条浮起的小纸，打字 · 画笔 · 橡皮擦；
//! 画笔、橡皮擦已选中时再点一次，上方弹出和白板同一张小纸（ink_pop.rs），画笔、颜色、粗细都是白板那一份（Sketcher、设置 [pen]）。
//! 按住条上空着的地方能拖开挪位置：位移由 page_view.rs 记着，条放在哪只有 page_shell.rs `pen` 一处算。
//! 只摆控件、把点了什么变成意图；页上怎么画在 page_ink.rs。样子在 [ui.page_pen]，钮同白板工具条 [ui.toolbar_tool]。

use kb_scene::{draw::Rect, ui::InkTool};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Input, Ui, id::Id as UiId};

use crate::{
    ink_pop::{InkPop, Pick, sample},
    page_shell,
    sketch::Sketcher,
};

/// 条上的三颗：打字（页上的笔收起来）、画笔、橡皮擦。
const TOOLS: [InkTool; 3] = [InkTool::Select, InkTool::Brush, InkTool::Eraser];

fn id(part: &str) -> UiId {
    UiId::new("page_pen").part(part)
}

fn inside(r: Rect, p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]
}

#[derive(Default)]
pub struct PagePen {
    /// 小纸开着。
    open: bool,
    pop: InkPop,
    /// 正在拖条：按下时指针离位移多远。
    grab: Option<[f32; 2]>,
    /// 上一帧条、三颗钮、小纸的矩形：按在条的空处才拖；按在条和小纸上不算在纸上画。
    bar: Option<Rect>,
    cells: Vec<Rect>,
    pop_rect: Option<Rect>,
}

impl PagePen {
    /// 指针在条或小纸上（页上的笔、点字都不接）。
    pub fn covers(&self, p: [f32; 2]) -> bool {
        self.bar.iter().chain(&self.pop_rect).any(|&r| inside(r, p))
    }

    /// 摆条（和开着的小纸）。paper：纸此刻的矩形；tool：页上当前的工具；offset：拖开的位移（屏幕像素，这里拖动时改，夹在窗口里）。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, paper: Rect, win: [f32; 2], d: f32, input: &Input, tool: InkTool, sk: &Sketcher, offset: &mut [f32; 2]) {
        // 拖条：按在条上、不在钮上就拖起来，按着跟着走，松手放下。
        if let Some(p) = input.pointer {
            if input.pressed && self.bar.is_some_and(|b| inside(b, p)) && !self.cells.iter().any(|&c| inside(c, p)) {
                self.grab = Some([p[0] - offset[0], p[1] - offset[1]]);
            }
            if let Some(g) = self.grab.filter(|_| input.down) {
                *offset = [p[0] - g[0], p[1] - g[1]];
            }
        }
        if !input.down {
            self.grab = None;
        }
        let btn = ui.size("toolbar_tool");
        let pad = theme.ui_style("page_pen", &[]).padding * d;
        let size = [pad + TOOLS.len() as f32 * (btn[0] + pad), btn[1] + pad * 2.0];
        let base = page_shell::pen(theme, paper, win, size, [0.0, 0.0], d);
        let r = page_shell::pen(theme, paper, win, size, *offset, d);
        *offset = [r[0] - base[0], r[1] - base[1]];
        ui.surface(id("bg"), r, "page_pen");
        self.cells = (0..TOOLS.len())
            .map(|k| {
                let x = r[0] + pad + k as f32 * (btn[0] + pad);
                [x, r[1] + pad, x + btn[0], r[1] + pad + btn[1]]
            })
            .collect();
        let on = |t: InkTool| Flags { selected: tool == t, disabled: false };
        ui.tool_button(id("select"), self.cells[0], Icon::Text, "toolbar_tool", "toolbar_tint", on(InkTool::Select));
        let c = self.cells[1];
        let icon = ui.size("icon");
        let (cx, cy) = ((c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0);
        let b = [cx - icon[0] / 2.0, cy - icon[1] / 2.0, cx + icon[0] / 2.0, cy + icon[1] / 2.0];
        let brush = sample(theme, &sk.brush, sk.color.as_deref(), sk.pen.size(&sk.brush, theme), sk.pen.alpha(&sk.brush, theme), b, d, 0);
        ui.stroke_button(id("brush"), c, "toolbar_tool", brush, on(InkTool::Brush));
        ui.icon_button_as(id("eraser"), self.cells[2], Icon::Eraser, "toolbar_tool", on(InkTool::Eraser));
        ui.claim(r);
        self.bar = Some(r);
        self.pop_rect = (self.open && tool != InkTool::Select).then(|| self.pop.frame(ui, theme, r, d, tool, sk));
    }

    /// 这一帧点了什么：换工具是 Pick::Tool（页上的工具，调用方记着），小纸里的交给 Sketcher。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, tool: InkTool, sk: &Sketcher) -> Option<Pick> {
        events.iter().find_map(|e| {
            if let Event::Clicked(i) = *e
                && let Some(t) = [("select", InkTool::Select), ("brush", InkTool::Brush), ("eraser", InkTool::Eraser)].into_iter().find(|(n, _)| i == id(n)).map(|(_, t)| t)
            {
                // 已选中的画笔、橡皮擦再点一次开关小纸；换工具收起小纸。
                self.open = t != InkTool::Select && t == tool && !self.open;
                self.pop.close();
                return Some(Pick::Tool(t));
            }
            self.open.then(|| self.pop.handle(e, theme, tool, sk)).flatten()
        })
    }
}
