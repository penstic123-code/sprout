//! 一帧的界面：立即模式。调用方每帧一个 Ui：Ui::new → 按层从下往上摆控件（`layer`）→ finish，拿到 DrawList 和事件。
//! 这个文件管命中、按下、焦点和"控件此刻该是什么样"；哪一层拿到指针在 hits.rs，各控件在 widgets/，画法在 paint.rs。

use kb_scene::draw::{DrawList, Point, Prim};
use kb_theme::{NodeStyle, Theme};

use crate::{
    Cursor, Event, Id, Input, Key, Layer, UiState,
    geom::{self, Rect},
};

/// 控件的几种状态，顺序就是主题里叠覆盖的顺序（`Theme::ui_style`）；状态位第 k 位对应第 k 个。
const STATES: [&str; 5] = ["hover", "focus", "selected", "press", "disabled"];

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
    /// 指针该是什么样（cursor.rs）：拖着的 > 指着的控件 > 箭头。
    pub cursor: Cursor,
    /// 正拖着东西：这时指针连输入框的 I 形也不让。
    pub cursor_held: bool,
    /// 这一帧按了 Esc、而且没有部件用掉它：外壳接着处理（escape.rs）。一次 Esc 只有一个消费者。
    pub escape: bool,
}

pub struct Ui<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) st: &'a mut UiState,
    pub(crate) input: &'a Input,
    pub(crate) dpr: f32,
    /// 秒；由调用方传入（kb-ui 不读时钟）。
    pub(crate) now: f64,
    pub(crate) items: Vec<Prim>,
    /// 弹出层画在所有东西上面。
    pub(crate) overlay: Vec<Prim>,
    /// 正在摆哪一层：这一层的控件只在指针归这一层时响应（hits.rs）；`Layer::POPUP` 的画进 overlay。
    layer: Layer,
    events: Vec<Event>,
    /// 本帧可聚焦的控件，按摆放顺序，Tab 在它们之间走。
    order: Vec<Id>,
    /// 当前的裁剪框（已和外层求交）：框外的部分不画，指针在框外时框里的控件不响应。
    clip: Vec<Rect>,
    /// 有悬停签在等时间到（widgets/tag.rs）：这一帧报"还在动"，到点才有下一帧来画它。
    pub(crate) waiting: bool,
    /// 这一帧指着的控件、正拖着的东西要的指针样子（cursor.rs）。
    pub(crate) cursor: Option<Cursor>,
    pub(crate) held: Option<Cursor>,
    /// 正在 `through` 里：画的面、摆的控件都不登记命中（悬停签、拖动签只是看的）。
    through: bool,
}

impl<'a> Ui<'a> {
    pub fn new(theme: &'a Theme, st: &'a mut UiState, input: &'a Input, dpr: f32, now: f64) -> Self {
        // 用鼠标点任何地方，键盘焦点就收起来。
        if input.pressed {
            st.focus = None;
        }
        st.esc_taken = false;
        if st.looks_of != theme.version {
            st.looks.clear();
            st.looks_of = theme.version;
        }
        Self { theme, st, input, dpr, now, items: Vec::new(), overlay: Vec::new(), layer: Layer::BASE, events: Vec::new(), order: Vec::new(), clip: Vec::new(), waiting: false, cursor: None, held: None, through: false }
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
        let animating = self.fade_pops() | self.st.styles.sweep() | self.st.floats.sweep() | self.waiting;
        if !std::mem::take(&mut self.st.tag_seen) {
            self.st.tag = None;
        }
        self.st.laid.retain(|_, (_, used)| std::mem::take(used));
        self.st.hits.flip();
        self.items.append(&mut self.overlay);
        let cursor = self.held.or(self.cursor).unwrap_or_default();
        let escape = self.input.key(Key::Escape) && !self.st.esc_taken;
        Output { list: DrawList { background: self.theme.global.background.0, items: self.items }, events: self.events, animating, cursor, cursor_held: self.held.is_some(), escape }
    }

    /// 部件要用这一帧的 Esc（收起自己）：按了且还没人用就返回 true 并记下，后面的部件和外壳都看不到它。
    pub(crate) fn take_escape(&mut self) -> bool {
        let hit = self.input.key(Key::Escape) && !self.st.esc_taken;
        self.st.esc_taken |= hit;
        hit
    }

    /// 在 layer 这一层里摆 f 的内容。层要从下往上摆：后摆的画在上面；谁拿到指针看命中表，和摆的先后无关。
    pub fn layer<R>(&mut self, layer: Layer, f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = std::mem::replace(&mut self.layer, layer);
        // 弹层画在独立清单里，不继承外层裁剪。弹层自己的滚动区仍要裁掉不可见行的点击。
        let saved = (layer == Layer::POPUP && outer != layer).then(|| std::mem::take(&mut self.clip));
        let out = f(self);
        if let Some(clip) = saved { self.clip = clip; }
        self.layer = outer;
        out
    }

    /// 这一帧的输入（拖动排序等要自己跟指针的调用方用）。
    pub fn input(&self) -> &Input {
        self.input
    }

    /// 当前这一层盖住 rect：落在里面的指针归这一层（及更高的层），不再给下面的。
    /// 画出来的面和控件已经自己登记（`hold`），这里只给没有面的整块（盖层页的整窗、聊天栏的壳、弹出层的整个平面）。
    pub fn claim(&mut self, rect: Rect) {
        self.st.hits.claim(self.layer, rect);
    }

    /// 在 f 里画的东西不登记命中、不挡指针：只是看的（悬停名字签、跟着指针的拖动签），指针照旧给下面。
    pub fn through<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let outer = std::mem::replace(&mut self.through, true);
        let out = f(self);
        self.through = outer;
        out
    }

    /// 画一块面（`draw_box`）、摆一个控件（`interact_as`）都经这里把它占的地方登记给当前层，调用方不用另写 claim：
    /// 以前要各处手写，漏了的钮这一块在命中表里还归白板，点它等于点白板（板上的 ✓、缩放 100%、状态条的撤销都吃过这个亏）。
    /// 裁剪框外的部分不占（滚出去的行不挡别处）；弹出层不受裁剪框限制，同 `reaches`。最底层不登记：没人登记的地方本来就归它。
    pub(crate) fn hold(&mut self, rect: Rect) {
        if self.through || self.layer == Layer::BASE {
            return;
        }
        let r = self.clip.last().map_or(rect, |c| geom::intersect(*c, rect));
        self.st.hits.claim(self.layer, r);
    }

    /// rect 有没有被更高的常驻层压着（上一帧的表）：排版用，压着就换个地方或不摆。
    pub fn covered(&self, rect: Rect) -> bool {
        self.st.hits.covered(self.layer, rect)
    }

    /// p 归哪一层（上一帧的表）。
    pub fn top(&self, p: Point) -> Layer {
        self.st.hits.top(p)
    }

    /// 调用方自己画好的图元（编辑页的纸和版面，kb-scene page/）：按摆的顺序画进当前层。
    pub fn prims(&mut self, items: impl IntoIterator<Item = Prim>) {
        self.sink().extend(items);
    }

    pub fn emit(&mut self, e: Event) {
        self.events.push(e);
    }

    /// 屏幕缩放（逻辑像素 → 屏幕像素）。
    pub fn dpr(&self) -> f32 {
        self.dpr
    }

    /// 某个部件在主题里的默认尺寸（物理像素）；排版时用。
    pub fn size(&self, part: &str) -> [f32; 2] {
        self.theme.ui.parts.get(part).and_then(|p| p.size).map_or([0.0, 0.0], |s| s.map(|v| v * self.dpr))
    }

    /// 在 rect（圆角 radius）里摆 f 的内容：画出来的被裁到 rect 里，框外的指针不算数。
    pub fn clipped<R>(&mut self, rect: Rect, radius: f32, f: impl FnOnce(&mut Self) -> R) -> R {
        let r = self.clip.last().map_or(rect, |c| geom::intersect(*c, rect));
        self.sink().push(Prim::Clip { rect: r, radius, corner: 1.0 });
        self.clip.push(r);
        let out = f(self);
        self.clip.pop();
        self.sink().push(Prim::Unclip);
        out
    }

    pub(crate) fn sink(&mut self) -> &mut Vec<Prim> {
        if self.in_popup() { &mut self.overlay } else { &mut self.items }
    }

    pub(crate) fn in_popup(&self) -> bool {
        self.layer == Layer::POPUP
    }

    /// 这一帧左键按下、或右键点了一下，而且落在 rect 外面（弹出菜单"点外面就收起"用）。
    pub fn pressed_outside(&self, rect: Rect) -> bool {
        (self.input.pressed || self.input.context) && self.input.pointer.is_some_and(|p| !geom::contains(rect, p))
    }

    /// 指针在 rect 里、归当前这一层、也没被裁掉。弹出层不受所在裁剪框限制（它画在 overlay 里，也不被裁）。
    pub(crate) fn reaches(&self, rect: Rect) -> bool {
        let inside = |p| geom::contains(rect, p) && self.st.hits.top(p) == self.layer && self.clip.last().is_none_or(|c| geom::contains(*c, p));
        self.input.pointer.is_some_and(inside)
    }

    /// 命中、按下、点击、焦点。点得了的控件指针是手。
    pub(crate) fn interact(&mut self, id: Id, rect: Rect, enabled: bool) -> Response {
        self.interact_as(id, rect, enabled, Cursor::Hand)
    }

    /// 同 `interact`，指着时的指针由控件说（能拖的是张开的手……）；灰掉的一律箭头，也不让下面的东西露出手来。
    pub(crate) fn interact_as(&mut self, id: Id, rect: Rect, enabled: bool, cursor: Cursor) -> Response {
        // 灰掉的也占着：它画在那儿，指针不该穿过它落到下面。
        self.hold(rect);
        self.cursor_over(rect, if enabled { cursor } else { Cursor::Arrow });
        if enabled {
            self.order.push(id);
        }
        let hover = enabled && self.reaches(rect);
        if hover && self.input.pressed && self.st.active.is_none() {
            self.st.active = Some(id);
        }
        if hover && self.input.context {
            self.emit(Event::Context(id));
        }
        let mine = self.st.active == Some(id);
        let focused = self.st.focus == Some(id);
        let by_key = focused && enabled && (self.input.key(Key::Enter) || self.input.key(Key::Space));
        Response { hover, pressed: mine && hover && self.input.down, clicked: enabled && ((self.input.released && mine && hover) || by_key), focused }
    }

    /// 能拖的一块（滑杆、色面）：在上面按下后，到松手为止每帧发 Slid（指针拖出框外也照样跟，值夹在 0–1）。
    /// 返回交互结果和这一帧的位置（没在拖是 None），调用方按它画头，不等下一帧把值传回来，拖起来不慢一拍。
    pub(crate) fn drag(&mut self, id: Id, rect: Rect, enabled: bool) -> (Response, Option<[f32; 2]>) {
        self.drag_grab(id, rect, 0.0, enabled)
    }

    /// 同 `drag`，但按下的命中区比 rect 每边大 grab：头（小圈）停在 rect 边上时，一半在框外，也要能抓住它拖；值仍按 rect 算、夹在 0–1。
    pub(crate) fn drag_grab(&mut self, id: Id, rect: Rect, grab: f32, enabled: bool) -> (Response, Option<[f32; 2]>) {
        let r = self.interact_as(id, [rect[0] - grab, rect[1] - grab, rect[2] + grab, rect[3] + grab], enabled, Cursor::Grab);
        let held = self.st.active == Some(id) && (self.input.down || self.input.released);
        if enabled && self.st.active == Some(id) && self.input.down {
            self.cursor_hold(Cursor::Grabbing);
        }
        let at = self.input.pointer.filter(|_| held && enabled).map(|p| {
            [(p[0] - rect[0]) / geom::width(rect).max(1.0), (p[1] - rect[1]) / geom::height(rect).max(1.0)].map(|v| v.clamp(0.0, 1.0))
        });
        if let Some(t) = at {
            self.emit(Event::Slid(id, t, self.input.released));
        }
        (r, at)
    }

    /// 样式过渡后的当前值：每帧给出目标样式，kb-motion 把当前值推向目标。按着时走 [motion] press（短），别的走 hover。
    pub(crate) fn style(&mut self, id: Id, part: &str, r: &Response, flags: Flags) -> NodeStyle {
        let on = [r.hover, r.focused, flags.selected, r.pressed, flags.disabled];
        let bits = on.iter().enumerate().fold(0, |b, (k, v)| b | (*v as u8) << k);
        let target = self.look(part, bits);
        let motion = self.theme.transition(if r.pressed { "press" } else { "hover" });
        self.st.styles.drive(id.part(part).0, target, motion, self.now)
    }

    /// 部件在一组状态下（状态位见 STATES）合好的样式。合一次要叠好几层覆盖，所以按（部件, 状态位）记住，
    /// 主题换了版本才重合，不每个控件每帧合一遍。
    pub(crate) fn look(&mut self, part: &str, bits: u8) -> NodeStyle {
        let theme = self.theme;
        *self.st.looks.entry((Id::new(part), bits)).or_insert_with(|| {
            let states: Vec<&str> = STATES.iter().enumerate().filter(|(k, _)| bits & (1 << k) != 0).map(|(_, s)| *s).collect();
            theme.ui_style(part, &states)
        })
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
