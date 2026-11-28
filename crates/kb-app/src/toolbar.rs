//! 白板底部居中的工具条（kb-ui 画，ui-redesign.md「白板」、design/ink.md「工具条」）：一条浮起的纸，
//! 选取 · 画笔 · 文字 · 卡片 · 白板 · 图片 ｜ 收集盒 · 撤销 · ⋯。钮只有图标，指针停一会儿钮上方出它的名字（kb-ui `hover_tag`，名字在主题 `[toolbar] tags`）。
//! "⋯"里是少用的手绘工具（贴纸、橡皮擦、套索），点开在条上方出一张小菜单。
//! 当前工具：选取的箭头涂黄（`[ui.toolbar_tint]`），画笔钮画的是当前画笔自己的一小段样条（带当前颜色、粗细、透明度），
//! "⋯"里的工具是当前工具时"⋯"垫底。画笔、贴纸、橡皮擦已选中时再点一次（"⋯"里再选一次），上方弹出一张浮起的小纸（ink_pop.rs）。
//! "卡片"、"文字"是"放一个"的工具（和画笔同一套当前工具 `Sketcher.tool`）：点钮拿在手里（钮垫底、指针变十字），在白板上点一下（没拖）才建，
//! 建完回到选取，Esc 或点"选取"放下（建的地方见 canvas.rs `release`、nav.rs `escape`）。已拿着"卡片"时再点，弹出卡面菜单（名单是 `[float_bar] faces`，
//! 名字在 `[toolbar] faces`；pop_menu.rs），选中的卡面用于之后新建的卡（快捷键 N 也是，N 照旧直接建在光标处），钮上卡片图标的淡彩垫这种卡面的底色。
//! "白板"：有选中把它们收进新框；"收集盒"角上是待整理数（没有就不画），点了叫出 / 收起托盘（同快捷键 I）。
//! 条上方一行"区域名 · n 张"（视野中心落在哪块展开的区域）；远看、小纸或菜单开着时不出。
//! 条放在哪只在 layers.rs `toolbar` 定（托盘升起时条坐在托盘上面）。只摆控件、把点了什么变成意图；手势在 sketch.rs，建东西走 canvas.rs / drop_in.rs / ops.rs。
//! 只在白板上：沉浸编辑页的笔条是 page_pen.rs（同一张小纸 ink_pop.rs、同一份 Sketcher）。

use kb_domain::{Id, Snapshot};
use kb_scene::{
    draw::{Color, Rect},
    ui::InkTool,
};
use kb_theme::{Lod, PatchEdit, Theme};
use kb_ui::{Event, Flags, Icon, Measure as _, Ui, font_of, id::Id as UiId};

use crate::{
    board_status::children_count,
    ink_pop::{InkPop, Pick, sample},
    layers,
    measure::Measure,
    pop_menu::{PopMenu, Row, column},
    sketch::Sketcher,
};

/// 已选中时再点一次弹出小纸的工具。
const POPS: [InkTool; 3] = [InkTool::Brush, InkTool::Deco, InkTool::Eraser];
/// "⋯"里的工具（顺序就是菜单顺序），带它在 `[toolbar] tags` 里的键。
const MORE: [(InkTool, Icon, &str); 3] = [(InkTool::Deco, Icon::Deco, "deco"), (InkTool::Eraser, Icon::Eraser, "eraser"), (InkTool::Lasso, Icon::Lasso, "lasso")];
/// 竖线前的七颗、后的三颗（钮名就是 `[toolbar] tags` 的键，也是 kb-ui id）。
const TOOLS: [&str; 7] = ["select", "brush", "text", "card", "board", "sheet", "image"];
const TAIL: [&str; 3] = ["inbox", "undo", "more"];
/// 便签卡面：新建时还要带上新建便签的颜色（[global] sticky），和以前的便签钮一样黄。
const STICKY: &str = "sticky";

pub enum Intent {
    /// 手绘工具这边的（换工具、小纸里的），交给 sketch.rs。
    Pen(Pick),
    /// 白板上的事（要整个 Cx，intents.rs 做）。
    Board(Act),
}

pub enum Act {
    /// 把选中的卡收进一个新框（未选中则建空子白板）。
    Board,
    /// 在当前白板新建一个可编辑表格卡片。
    Sheet,
    /// 选附件（图片 / 音视频 / Markdown / PDF / CSV）直接放上当前白板。
    Attach,
    /// 叫出 / 收起白板托盘（同快捷键 I）。
    Tray,
    Undo,
}

/// 这一帧工具条要的（都只读）。
pub struct In<'a> {
    pub theme: &'a Theme,
    /// 白板露出来的那块（layers.rs `board_area`）。
    pub area: Rect,
    pub d: f32,
    pub sk: &'a Sketcher,
    /// 远看："区域名 · n 张"那行退下。
    pub far: bool,
    /// 收集盒待整理几条（0 = 钮上不画数）、托盘开着没有（收集盒钮垫底）、托盘升起了几成（条坐在它上面）。
    pub waiting: usize,
    pub tray: bool,
    pub rise: f32,
}

#[derive(Default)]
pub struct Toolbar {
    /// 弹出块开着：画笔、贴纸或橡皮擦的。
    open: Option<InkTool>,
    pop: InkPop,
    /// "⋯"的菜单开着。
    more: bool,
    /// "卡片"钮的卡面菜单：一行一种卡面，点了是它的名字（None = 名单第一格，默认卡，不写样式）。
    cards: Option<PopMenu<Option<String>, ()>>,
    /// 新建的卡用哪种卡面（None = 默认卡）。
    face: Option<String>,
    /// 这一帧"卡片"钮的位置；卡面菜单的锚：钮左边、条上方 gap 处的一点（菜单往右摆，下面放不下就翻到它上方）。
    card_at: Rect,
    menu_at: Rect,
    /// 钮上卡片图标垫的底色：按（主题版本，卡面）记住，不每帧合样式。
    fill: Option<(u64, Option<String>, Color)>,
    measure: Measure,
    /// "区域名 · n 张"：按（快照版本，区域）记住，不每帧扫一遍实例。
    note: Option<(u64, Id, String, usize)>,
}

fn id(name: &str) -> UiId {
    UiId::new("toolbar").part(name)
}

/// 在格子正中取一个 size 大的盒子。
fn centered(cell: Rect, size: [f32; 2]) -> Rect {
    let (cx, cy) = ((cell[0] + cell[2]) / 2.0, (cell[1] + cell[3]) / 2.0);
    [cx - size[0] / 2.0, cy - size[1] / 2.0, cx + size[0] / 2.0, cy + size[1] / 2.0]
}

/// 卡面 face 的新卡写进实例的样式覆盖：写上卡面；便签再带新建便签的颜色。None（默认卡）不写。
fn style_of(theme: &Theme, face: Option<&str>) -> Option<String> {
    let f = face?;
    let text = PatchEdit::Face(Some(f.into())).apply(None).ok().flatten();
    if f != STICKY {
        return text;
    }
    PatchEdit::Tint(Some(theme.global.sticky.clone())).apply(text.as_deref()).ok().flatten()
}

/// 条上方一行"区域名 · n 张"（底边在 bottom）：水平居中、不可点。
fn note(measure: &mut Measure, ui: &mut Ui, theme: &Theme, mid: f32, bottom: f32, d: f32, (title, n): (&str, usize)) {
    let ns = theme.ui_style("toolbar_note", &[]);
    let gap = ns.padding * d;
    let (title, fade) = theme.shown_title(title);
    let text = &format!("{title} · {n} 张");
    // label 的字左边留 padding：两边各加一份，字才居中、不被截。
    let nw = (measure.width(text, font_of(&ns.title, &theme.global.font), ns.title.size, ns.title.weight, ns.title.tracking) * d).ceil() + gap * 2.0;
    ui.label_faded([mid - nw / 2.0, bottom - ns.size[1] * d, mid + nw / 2.0, bottom], text, "toolbar_note", fade);
}

impl Toolbar {
    /// 开着哪个弹出块（截图用）。
    pub fn open(&mut self, t: InkTool) {
        self.open = Some(t);
    }

    /// 截图用：小纸里的调色板展开。
    pub fn expand(&mut self, theme: &Theme, sk: &Sketcher) {
        self.pop.expand(theme, sk);
    }

    /// 截图用："⋯"的菜单开着。
    pub fn show_more(&mut self) {
        self.more = true;
    }

    /// 截图用：当前卡面是 face，卡面菜单开着（先摆过一帧，才有"卡片"钮的位置）。
    pub fn show_cards(&mut self, theme: &Theme, face: Option<&str>) {
        self.face = face.map(String::from);
        self.open_cards(theme);
    }

    /// 截图用：上一帧"卡片"钮的位置（指针停上去出名字签）。
    pub fn card_at(&self) -> Rect {
        self.card_at
    }

    /// 新建的卡写什么样式覆盖（工具条"卡片"钮和快捷键 N 共用）。
    pub fn card_style(&self, theme: &Theme) -> Option<String> {
        style_of(theme, self.face.as_deref())
    }

    /// 在白板上按下：卡面菜单开着就收起（点别处收起）。
    pub fn dismiss(&mut self) {
        self.cards = None;
    }

    /// 框 frame（展开的区域的实例）的"名字 · n 张"，记在条上等 `frame` 画；没有框就不画这一行。换了版本或区域才重算。
    pub fn note(&mut self, snap: &Snapshot, frame: Option<Id>) {
        let Some(f) = frame else {
            self.note = None;
            return;
        };
        if !matches!(&self.note, Some((rev, at, ..)) if *rev == snap.rev && *at == f) {
            let title = snap.instances.iter().find(|i| i.id == f).and_then(|i| snap.nodes.get(&i.node)).map(|n| n.title.as_str()).unwrap_or_default();
            self.note = Some((snap.rev, f, title.to_string(), children_count(snap, Some(f))));
        }
    }

    /// 卡片图标垫的底色：当前卡面的新卡在卡片级的底色（和建出来的卡同一份样式）。
    fn card_fill(&mut self, theme: &Theme) -> Color {
        if let Some((v, f, c)) = &self.fill
            && *v == theme.version
            && *f == self.face
        {
            return *c;
        }
        let patch = self.card_style(theme).and_then(|t| theme.parse_patch(&t).ok());
        let c = theme.look(Lod::Card, "note", &[], patch.as_ref(), None, &[]).style.fill.0;
        self.fill = Some((theme.version, self.face.clone(), c));
        c
    }

    /// 卡面菜单：从"卡片"钮左边往右摆、落在条上方，一行一种卡面，当前的那行垫底。
    fn open_cards(&mut self, theme: &Theme) {
        let rows = theme
            .float_bar
            .faces
            .iter()
            .enumerate()
            .map(|(k, n)| {
                let face = (k > 0).then(|| n.clone());
                let selected = face == self.face;
                Row { act: face, icon: Some(Icon::Card), label: theme.toolbar.faces.get(n).cloned().unwrap_or_default(), selected }
            })
            .collect();
        let mut m = PopMenu::new("toolbar_cards");
        m.open(self.menu_at, column(rows), None, ());
        self.cards = Some(m);
    }

    /// 摆工具条、开着的小纸或菜单、悬停的名字签、上方那行字；占的地方都登记进命中表。
    pub fn frame(&mut self, ui: &mut Ui, a: &In) {
        let (theme, d, sk) = (a.theme, a.d, a.sk);
        let btn = ui.size("toolbar_tool");
        let pad = theme.ui_style("toolbar_tool", &[]).padding * d;
        let tools = TOOLS.len();
        // 一道竖线（两边各留一份空）。
        let rule = pad * 2.0;
        let w = pad + (tools + TAIL.len()) as f32 * (btn[0] + pad) + rule;
        let r = layers::toolbar(theme, a.area, [w, btn[1] + pad * 2.0], d, a.rise);
        ui.surface(id("bg"), r, "toolbar");
        let at = |k: usize| {
            let x = r[0] + pad + k as f32 * (btn[0] + pad) + if k >= tools { rule } else { 0.0 };
            [x, r[1] + pad, x + btn[0], r[1] + pad + btn[1]]
        };
        let on = |t: InkTool| Flags { selected: sk.tool == t, disabled: false };
        ui.tool_button(id("select"), at(0), Icon::Pointer, "toolbar_tool", "toolbar_tint", on(InkTool::Select));
        let sample_box = centered(at(1), ui.size("icon"));
        let brush = sample(theme, &sk.brush, sk.color.as_deref(), sk.pen.size(&sk.brush, theme), sk.pen.alpha(&sk.brush, theme), sample_box, d, 0);
        ui.stroke_button(id("brush"), at(1), "toolbar_tool", brush, on(InkTool::Brush));
        ui.icon_button_as(id("text"), at(2), Icon::Text, "toolbar_tool", on(InkTool::Text));
        let fill = self.card_fill(theme);
        self.card_at = at(3);
        ui.filled_button(id("card"), at(3), Icon::Card, "toolbar_tool", Some(fill), Flags { selected: self.cards.is_some() || sk.tool == InkTool::Card, disabled: false });
        ui.icon_button_as(id("board"), at(4), Icon::Board, "toolbar_tool", Flags::default());
        ui.icon_button_as(id("sheet"), at(5), Icon::Rows, "toolbar_tool", Flags::default());
        ui.icon_button_as(id("image"), at(6), Icon::Clip, "toolbar_tool", Flags::default());
        let x = at(tools)[0] - rule / 2.0 - pad / 2.0;
        ui.divider([x, r[1] + pad * 2.0, x, r[3] - pad * 2.0]);
        ui.icon_button_as(id("inbox"), at(tools), Icon::Inbox, "toolbar_glyph", Flags { selected: a.tray, disabled: false });
        if a.waiting > 0 {
            let c = at(tools);
            ui.badge(id("inbox"), [c[2], c[1]], &a.waiting.to_string(), "toolbar_badge", &mut self.measure);
        }
        ui.icon_button_as(id("undo"), at(tools + 1), Icon::Undo, "toolbar_glyph", Flags::default());
        let in_more = MORE.iter().any(|(t, ..)| *t == sk.tool);
        ui.icon_button_as(id("more"), at(tools + 2), Icon::More, "toolbar_glyph", Flags { selected: self.more || in_more, disabled: false });
        ui.claim(r);
        // 名字签坐在条上方 gap 处；那行字再往上隔一层签高。
        let gap = theme.ui_style("toolbar_note", &[]).padding * d;
        self.menu_at = [self.card_at[0], r[1] - gap, self.card_at[0], r[1] - gap];
        for (k, name) in TOOLS.iter().chain(TAIL.iter()).enumerate() {
            let c = at(k);
            ui.hover_tag(id(name), c, [(c[0] + c[2]) / 2.0, r[1] - gap], theme.toolbar.tag(name), "toolbar_tag", &mut self.measure);
        }
        if let Some(t) = self.open.filter(|t| *t == sk.tool) {
            _ = self.pop.frame(ui, theme, r, d, t, sk);
        } else if self.more {
            self.menu(ui, theme, r, d, sk);
        } else if let Some(m) = &mut self.cards {
            m.frame(ui, theme, d, a.area);
        } else if let Some((_, _, title, n)) = self.note.as_ref().filter(|_| !a.far) {
            let top = r[1] - gap - ui.size("toolbar_tag")[1];
            note(&mut self.measure, ui, theme, (r[0] + r[2]) / 2.0, top - gap, d, (title, *n));
        }
    }

    /// "⋯"的小菜单：条上方、右边和条对齐，一行一个工具（图标 + 名字），当前工具那行垫底。
    fn menu(&self, ui: &mut Ui, theme: &Theme, bar: Rect, d: f32, sk: &Sketcher) {
        let pad = theme.ui_style("board_menu", &[]).padding * d;
        let (w, ih) = (ui.size("board_menu")[0], ui.size("board_item")[1]);
        let h = MORE.len() as f32 * ih + pad * 2.0;
        let gap = theme.ui_style("toolbar_note", &[]).padding * d;
        let rect = [bar[2] - w, bar[1] - gap - h, bar[2], bar[1] - gap];
        ui.surface(id("menu"), rect, "board_menu");
        for (k, (t, icon, key)) in MORE.iter().enumerate() {
            let row = [rect[0] + pad, rect[1] + pad + k as f32 * ih, rect[2] - pad, rect[1] + pad + (k + 1) as f32 * ih];
            ui.button_as(id("more").child(k), row, Some(*icon), theme.toolbar.tag(key), "board_item", Flags { selected: sk.tool == *t, disabled: false });
        }
        ui.claim(rect);
    }

    /// 换成工具 t：画笔、贴纸、橡皮擦已经是当前工具时开关小纸，别的收起小纸。
    fn pick(&mut self, t: InkTool, sk: &Sketcher) -> Intent {
        self.open = if POPS.contains(&t) && sk.tool == t && self.open != Some(t) { Some(t) } else { None };
        self.pop.close();
        self.more = false;
        Intent::Pen(Pick::Tool(t))
    }

    /// 点了"卡片"钮：菜单开着就收起；已拿着卡片工具，开卡面菜单；否则拿起卡片工具。
    fn card(&mut self, theme: &Theme, sk: &Sketcher) -> Option<Intent> {
        if self.cards.take().is_some() {
            self.more = false;
            return None;
        }
        if sk.tool == InkTool::Card {
            (self.more, self.open) = (false, None);
            self.open_cards(theme);
            return None;
        }
        Some(self.pick(InkTool::Card, sk))
    }

    /// 这一帧点了什么。小纸里的事交给 ink_pop；卡面菜单里点了一行就记下卡面（卡片工具还拿着）。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, sk: &Sketcher) -> Option<Intent> {
        if let Some((face, ())) = self.cards.as_mut().and_then(|m| m.handle(events)) {
            (self.face, self.cards) = (face, None);
            return None;
        }
        events.iter().find_map(|e| {
            if let Event::Clicked(i) = *e {
                if i == id("card") {
                    return self.card(theme, sk);
                }
                // 点了条上别的钮：卡面菜单收起。
                if TOOLS.iter().chain(TAIL.iter()).any(|n| i == id(n)) || (0..MORE.len()).any(|k| i == id("more").child(k)) {
                    self.cards = None;
                }
                if i == id("text") {
                    return Some(self.pick(InkTool::Text, sk));
                }
                if i == id("select") {
                    return Some(self.pick(InkTool::Select, sk));
                }
                if i == id("brush") {
                    return Some(self.pick(InkTool::Brush, sk));
                }
                if i == id("more") {
                    self.more = !self.more;
                    self.open = None;
                    return None;
                }
                if let Some(k) = (0..MORE.len()).find(|&k| i == id("more").child(k)) {
                    return Some(self.pick(MORE[k].0, sk));
                }
                let act = [("board", Act::Board), ("sheet", Act::Sheet), ("image", Act::Attach), ("inbox", Act::Tray), ("undo", Act::Undo)];
                if let Some((_, it)) = act.into_iter().find(|(n, _)| i == id(n)) {
                    self.more = false;
                    return Some(Intent::Board(it));
                }
            }
            self.open.and_then(|t| self.pop.handle(e, theme, t, sk)).map(Intent::Pen)
        })
    }
}
