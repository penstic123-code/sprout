//! 一帧的界面：立即模式。调用方每帧 Ui::new → 摆控件 → finish，拿到 DrawList 和事件。
//! 这个文件管命中、按下、焦点和"控件此刻该是什么样"；各控件在 widgets/，画法在 paint.rs。

use kb_scene::draw::{DrawList, Prim};
use kb_theme::{NodeStyle, Theme};

use crate::{
    Event, Id, Input, Key, UiState,
    geom::{self, Rect},
};

/// 一个控件此刻和指针、键盘的关系。
#[derive(Clone, Copy, Debug, Default)]
pub struct Response {
    pub hover: bool,
    pub pressed: bool,
    pub clicked: bool,
    pub focused: bool,
}

/// 调用方给控件的状态；悬停、按下、聚焦由 kb-ui 自己判断。
#[derive(Clone, Copy, Debug, Default)]
pub struct Flags {
    pub selected: bool,
    pub disabled: bool,
}

pub struct Output {
    pub list: DrawList,
    pub events: Vec<Event>,
    /// 还有过渡在跑：要继续重绘；静止时不刷新（design/visual.md）。
    pub animating: bool,
}

pub struct Ui<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) st: &'a mut UiState,
    pub(crate) input: &'a Input,
    pub(crate) dpr: f32,
    /// 秒；由调用方传入（kb-ui 不读时钟）。
    pub(crate) now: f64,
    items: Vec<Prim>,
    /// 弹出层画在所有东西上面。
    overlay: Vec<Prim>,
    /// 正在摆弹出层里的控件：它们画进 overlay，也是弹出时唯一能响应指针的。
    pub(crate) in_popup: bool,
    events: Vec<Event>,
    /// 本帧可聚焦的控件，按摆放顺序，Tab 在它们之间走。
    order: Vec<Id>,
    /// 当前的裁剪框（已和外层求交）：框外的部分不画，指针在框外时框里的控件不响应。
    clip: Vec<Rect>,
}

impl<'a> Ui<'a> {
    pub fn new(theme: &'a Theme, st: &'a mut UiState, input: &'a Input, dpr: f32, now: f64) -> Self {
        // 用鼠标点任何地方，键盘焦点就收起来。
        if input.pressed {
            st.focus = None;
        }
        Self { theme, st, input, dpr, now, items: Vec::new(), overlay: Vec::new(), in_popup: false, events: Vec::new(), order: Vec::new(), clip: Vec::new() }
    }

    pub fn finish(mut self) -> Output {
        let forward = self.input.key(Key::Tab);
        let backward = self.input.key(Key::BackTab);
        let n = self.order.len();
        if (forward || backward) && n > 0 {
            let at = self.st.focus.and_then(|f| self.order.iter().position(|o| *o == f));
            // 没有焦点时：Tab 到第一个，Shift+Tab 到最后一个。
            let next = match (at, forward) {
                (None, true) => 0,
                (None, false) => n - 1,
                (Some(i), true) => (i + 1) % n,
                (Some(i), false) => (i + n - 1) % n,
            };
            self.st.focus = Some(self.order[next]);
        }
        if self.input.released {
            self.st.active = None;
        }
        let animating = self.st.styles.sweep() | self.st.floats.sweep();
        self.st.laid.retain(|_, (_, used)| std::mem::take(used));
        self.items.append(&mut self.overlay);
        Output { list: DrawList { background: self.theme.global.background.0, items: self.items }, events: self.events, animating }
    }

    pub fn emit(&mut self, e: Event) {
        self.events.push(e);
    }

    /// 某个部件在主题里的默认尺寸（物理像素）；排版时用。
    pub fn size(&self, part: &str) -> [f32; 2] {
        self.theme.ui.parts.get(part).and_then(|p| p.size).map_or([0.0, 0.0], |s| s.map(|v| v * self.dpr))
    }

    /// 在 rect（圆角 radius）里摆 f 的内容：画出来的被裁到 rect 里，框外的指针不算数。
    pub(crate) fn clipped<R>(&mut self, rect: Rect, radius: f32, f: impl FnOnce(&mut Self) -> R) -> R {
        let r = self.clip.last().map_or(rect, |c| geom::intersect(*c, rect));
        self.sink().push(Prim::Clip { rect: r, radius });
        self.clip.push(r);
        let out = f(self);
        self.clip.pop();
        self.sink().push(Prim::Unclip);
        out
    }

    pub(crate) fn sink(&mut self) -> &mut Vec<Prim> {
        if self.in_popup { &mut self.overlay } else { &mut self.items }
    }

    /// 命中、按下、点击、焦点。弹出层开着时只有它自己（和它的触发器）响应指针。
    pub(crate) fn interact(&mut self, id: Id, rect: Rect, enabled: bool) -> Response {
        if enabled {
            self.order.push(id);
        }
        let reachable = self.st.open.is_none() || self.st.open == Some(id) || self.in_popup;
        // 弹出层不受所在裁剪框限制（它画在 overlay 里，也不被裁）。
        let inside = |p| geom::contains(rect, p) && (self.in_popup || self.clip.last().is_none_or(|c| geom::contains(*c, p)));
        let hover = enabled && reachable && self.input.pointer.is_some_and(inside);
        if hover && self.input.pressed && self.st.active.is_none() {
            self.st.active = Some(id);
        }
        let mine = self.st.active == Some(id);
        let focused = self.st.focus == Some(id);
        let by_key = focused && enabled && (self.input.key(Key::Enter) || self.input.key(Key::Space));
        Response { hover, pressed: mine && hover && self.input.down, clicked: enabled && ((self.input.released && mine && hover) || by_key), focused }
    }

    /// 样式过渡后的当前值：每帧给出目标样式，kb-motion 把当前值推向目标。
    pub(crate) fn style(&mut self, id: Id, part: &str, r: &Response, flags: Flags) -> NodeStyle {
        let mut states = Vec::new();
        if r.hover {
            states.push("hover");
        }
        if r.focused {
            states.push("focus");
        }
        if flags.selected {
            states.push("selected");
        }
        if r.pressed {
            states.push("press");
        }
        if flags.disabled {
            states.push("disabled");
        }
        let target = self.theme.ui_style(part, &states);
        self.st.styles.drive(id.part(part).0, target, self.theme.transition("hover"), self.now)
    }

    /// 单个数的过渡（旋钮位置、面板高度），用主题的默认过渡。
    pub(crate) fn glide(&mut self, key: Id, target: f32) -> f32 {
        self.st.floats.drive(key.0, target, self.theme.transition("default"), self.now)
    }

    /// 可点的一块：命中 + 状态样式 + 画底。返回（交互结果、实际画出的矩形、当前样式）。
    pub(crate) fn pressable(&mut self, id: Id, rect: Rect, part: &str, flags: Flags) -> (Response, Rect, NodeStyle) {
        let r = self.interact(id, rect, !flags.disabled);
        let style = self.style(id, part, &r, flags);
        let drawn = self.draw_box(id, rect, &style);
        (r, drawn, style)
    }
}
