//! 卡片聚焦看与沉浸编辑页的工具条：默认直接作为 Markdown 卡片编辑（不设多余的「打字」钮），
//! 纸下居中一条浮起的小纸：画笔 · 橡皮擦 · 附件。
//! 点画笔 / 橡皮擦开启绘制并自动弹出笔刷调色浮窗（ink_pop.rs，与白板共用 Sketcher 与设置 `[pen]`），
//! 落笔起画自动收起浮窗，再点一次画笔 / 橡皮擦关闭绘制回到 Markdown 编辑。
//! 按住条上空着的地方能拖开挪位置：位移由调用方记着，条放在哪只有 page_shell.rs `pen` 一处算。
//! 只摆控件、把点了什么变成意图；页上怎么画在 page_ink.rs。样子在 [ui.page_pen]，钮同白板工具条 [ui.toolbar_tool]。

use kb_ui::geom::contains;
use kb_scene::{draw::Rect, ui::InkTool};
use kb_theme::Theme;
use kb_ui::{Cursor, Event, Flags, Icon, Input, Ui, id::Id as UiId};

use crate::{
    ink_pop::{InkPop, Pick, sample},
    page_shell,
    sketch::Sketcher,
};

/// 条上的三颗：画笔（开/关绘制并弹笔刷调色浮窗）、橡皮擦（开/关擦除）、添加附件（图片 / 音频 / 视频）。
const COUNT: usize = 3;

/// 沉浸编辑页底部工具条点出来的意图。
pub enum PenAction {
    Pick(Pick),
    Attach,
}

fn id(part: &str) -> UiId {
    UiId::new("page_pen").part(part)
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
        self.bar.iter().chain(&self.pop_rect).any(|&r| contains(r, p))
    }

    /// 捕获当前条与小纸矩形的命中闭包（供聚焦看在不借用 `self.pen` 时判点外）。
    pub fn covers_fn(&self) -> impl Fn([f32; 2]) -> bool + Copy {
        let (bar, pop) = (self.bar, self.pop_rect);
        move |p: [f32; 2]| bar.is_some_and(|r| contains(r, p)) || pop.is_some_and(|r| contains(r, p))
    }

    /// 笔刷调色浮窗是否正开着（Esc 分层关闭用）。
    pub fn pop_open(&self) -> bool {
        self.open
    }

    /// 落笔起画或关页时收起笔刷调色浮窗，不遮挡画布。
    pub fn close_pop(&mut self) {
        self.open = false;
        self.pop.close();
    }

    /// 不画工具条时（如翻面、收起、展开进编辑页）清空上一帧的命中矩形，避免幽灵热区挡住罩子或卡片点击。
    pub fn clear_hits(&mut self) {
        self.bar = None;
        self.pop_rect = None;
        self.cells.clear();
        self.grab = None;
    }

    /// 摆条（和开着的小纸）。paper：纸此刻的矩形；tool：页上当前的工具；offset：拖开的位移（屏幕像素，这里拖动时改，夹在窗口里）。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, paper: Rect, win: [f32; 2], d: f32, input: &Input, tool: InkTool, sk: &Sketcher, offset: &mut [f32; 2]) {
        // 拖条：按在条上、不在钮上就拖起来，按着跟着走，松手放下。
        if let Some(p) = input.pointer {
            if input.pressed && self.bar.is_some_and(|b| contains(b, p)) && !self.cells.iter().any(|&c| contains(c, p)) {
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
        let size = [pad + COUNT as f32 * (btn[0] + pad), btn[1] + pad * 2.0];
        let base = page_shell::pen(theme, paper, win, size, [0.0, 0.0], d);
        let r = page_shell::pen(theme, paper, win, size, *offset, d);
        *offset = [r[0] - base[0], r[1] - base[1]];
        ui.surface(id("bg"), r, "page_pen");
        self.cells = (0..COUNT)
            .map(|k| {
                let x = r[0] + pad + k as f32 * (btn[0] + pad);
                [x, r[1] + pad, x + btn[0], r[1] + pad + btn[1]]
            })
            .collect();
        let on = |t: InkTool| Flags { selected: tool == t, disabled: false };
        let c = self.cells[0];
        let icon = ui.size("icon");
        let (cx, cy) = ((c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0);
        let b = [cx - icon[0] / 2.0, cy - icon[1] / 2.0, cx + icon[0] / 2.0, cy + icon[1] / 2.0];
        let brush = sample(theme, &sk.brush, sk.color.as_deref(), sk.pen.size(&sk.brush, theme), sk.pen.alpha(&sk.brush, theme), b, d, 0);
        ui.stroke_button(id("brush"), c, "toolbar_tool", brush, on(InkTool::Brush));
        ui.icon_button_as(id("eraser"), self.cells[1], Icon::Eraser, "toolbar_tool", on(InkTool::Eraser));
        ui.icon_button_as(id("attach"), self.cells[2], Icon::Clip, "toolbar_tool", Flags::default());
        // 条上钮以外的地方能拖开。
        if self.grab.is_some() {
            ui.cursor_hold(Cursor::Grabbing);
        }
        ui.cursor_over(r, Cursor::Grab);
        ui.claim(r);
        self.bar = Some(r);
        self.pop_rect = (self.open && tool != InkTool::Select).then(|| self.pop.frame(ui, theme, r, d, tool, sk));
    }

    /// 这一帧点了什么：点画笔 / 橡皮擦开启绘制并自动弹出调色浮窗，再点一次关闭绘制回到 Markdown 编辑；附件钮开选文件框。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, tool: InkTool, sk: &Sketcher) -> Option<PenAction> {
        events.iter().find_map(|e| {
            if let Event::Clicked(i) = *e {
                if i == id("attach") {
                    self.close_pop();
                    return Some(PenAction::Attach);
                }
                if let Some(t) = [("brush", InkTool::Brush), ("eraser", InkTool::Eraser)].into_iter().find(|(n, _)| i == id(n)).map(|(_, t)| t) {
                    if tool == t {
                        self.close_pop();
                        return Some(PenAction::Pick(Pick::Tool(InkTool::Select)));
                    }
                    self.open = true;
                    self.pop.close();
                    return Some(PenAction::Pick(Pick::Tool(t)));
                }
            }
            self.open.then(|| self.pop.handle(e, theme, tool, sk)).flatten().map(PenAction::Pick)
        })
    }
}
