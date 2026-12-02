//! 白板底部居中的工具条（kb-ui 画，ui-redesign.md「白板」、design/ink.md「工具条」）：一条浮起的纸，
//! 选取 · 卡片 · 画笔 · 文字 · 白板 ｜ 撤销 · ⋯。钮只有图标，指针停一会儿钮上方出它的名字（kb-ui `hover_tag`，名字在主题 `[toolbar] tags`）。
//! "⋯"里是少用的：橡皮擦、贴纸、套索、表格（工具），传送门、附件（一次性的事），点开在条上方出一张小菜单。
//! 当前工具：选取的箭头涂黄（`[ui.toolbar_tint]`），画笔钮画的是当前画笔自己的一小段样条（带当前颜色、粗细、透明度），
//! "⋯"里的工具是当前工具时"⋯"垫底。画笔、贴纸、橡皮擦已选中时再点一次（"⋯"里再选一次），上方弹出一张浮起的小纸（ink_pop.rs）。
//! "卡片"、"文字"是"放一个"的工具（和画笔同一套当前工具 `Sketcher.tool`）：点钮拿在手里（钮垫底、指针变十字），在白板上点一下（没拖）才建，
//! 建完回到选取，Esc 或点"选取"放下（建的地方见 canvas.rs `release`、nav.rs `escape`）。已拿着"卡片"时再点，弹出卡面菜单（名单是 `[float_bar] faces`，
//! 名字在 `[toolbar] faces`；pop_menu.rs），选中的卡面用于之后新建的卡（快捷键 N 也是，N 照旧直接建在光标处），钮上卡片图标的淡彩垫这种卡面的底色。
//! "白板"：有选中把它们收进新框。收集盒没有钮：条左上角外沿挂着待整理数的小胶囊（没有就不画），轻点叫出 / 收起托盘（同快捷键 I）。
//! 条放在哪只在 layers.rs `toolbar` 定（托盘升起时条坐在托盘上面）。只摆控件、把点了什么变成意图；手势在 sketch.rs，建东西走 canvas.rs / drop_in.rs / ops.rs。
//! 只在白板上：沉浸编辑页的笔条是 page_pen.rs（同一张小纸 ink_pop.rs、同一份 Sketcher）。

use kb_scene::{
    draw::{Color, Rect},
    ui::InkTool,
};
use kb_theme::{Lod, PatchEdit, Theme};
use kb_ui::{Event, Flags, Icon, Ui, id::Id as UiId};

use crate::{
    ink_pop::{InkPop, Pick, sample},
    layers,
    measure::Measure,
    pop_menu::{PopMenu, Row, column},
    sketch::Sketcher,
};

/// 已选中时再点一次弹出小纸的工具。
const POPS: [InkTool; 3] = [InkTool::Brush, InkTool::Deco, InkTool::Eraser];
/// "⋯"菜单里的一行：换工具，或做一件一次性的事（放传送门、选附件）。
#[derive(Clone, Copy, PartialEq)]
enum Item {
    Tool(InkTool),
    Portal,
    Attach,
}
/// "⋯"里的东西（顺序就是菜单顺序），带它在 `[toolbar] tags` 里的键。
const MORE: [(Item, Icon, &str); 6] = [
    (Item::Tool(InkTool::Eraser), Icon::Eraser, "eraser"),
    (Item::Tool(InkTool::Deco), Icon::Deco, "deco"),
    (Item::Tool(InkTool::Lasso), Icon::Lasso, "lasso"),
    (Item::Tool(InkTool::Sheet), Icon::Rows, "sheet"),
    (Item::Portal, Icon::Portal, "portal"),
    (Item::Attach, Icon::Clip, "image"),
];
/// 竖线前的五颗、后的两颗（钮名就是 `[toolbar] tags` 的键，也是 kb-ui id）。
const TOOLS: [&str; 5] = ["select", "card", "brush", "text", "board"];
const TAIL: [&str; 2] = ["undo", "more"];
/// 便签卡面：新建时还要带上新建便签的颜色（[global] sticky），和以前的便签钮一样黄。
const STICKY: &str = "sticky";

pub enum Intent {
    /// 手绘工具这边的（换工具、小纸里的），交给 sketch.rs。
    Pen(Pick),
    /// 白板上的事（要整个 Cx，intents.rs 做）。
    Board(Act),
    /// 双击"放一个"的钮：拿着这个工具连着放，直到 Esc 或点别的钮（`Sketcher::keep`）。
    Keep(InkTool),
}

pub enum Act {
    /// 选目的地后放置传送门。
    Portal,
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
    /// 收集盒待整理几条（0 = 条角上不画数）、托盘升起了几成（条坐在它上面）。
    pub waiting: usize,
    pub rise: f32,
    /// 正拖着白板卡：0 条待整理时也画出空胶囊，当拖进收集盒的落点。
    pub dragging: bool,
}

#[derive(Default)]
pub struct Toolbar {
    /// 弹出块开着：画笔、贴纸或橡皮擦的。
    open: Option<InkTool>,
    pop: InkPop,
    /// "⋯"的菜单（一行一个工具）；more_asked：这一帧要开它（点了钮 / 截图），下一次摆条时按当时的条位置开。
    more: Option<PopMenu<Item, ()>>,
    more_asked: bool,
    /// "卡片"钮的卡面菜单：一行一种卡面，点了是它的名字（None = 名单第一格，默认卡，不写样式）。
    cards: Option<PopMenu<Option<String>, ()>>,
    /// 新建的卡用哪种卡面（None = 默认卡）。
    face: Option<String>,
    /// 这一帧"卡片"钮的位置；条角上待整理数的位置（白板拖卡进收集盒的落点，没有数时是空矩形）；卡面菜单的锚。
    card_at: Rect,
    inbox_at: Rect,
    menu_at: Rect,
    more_at: Rect,
    /// 钮上卡片图标垫的底色：按（主题版本，卡面）记住，不每帧合样式。
    fill: Option<(u64, Option<String>, Color)>,
    /// 上一次点的"放一个"钮和时刻：同一颗钮 [`DOUBLE_CLICK`] 内再点一下就是连放。
    last_tap: Option<(&'static str, std::time::Instant)>,
    measure: Measure,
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

/// 工具条的高（物理像素）：一颗钮加上下内边距；摆条和别处避开条（浮窗全屏）都只取这一个。
pub fn height(theme: &Theme, d: f32) -> f32 {
    let t = theme.ui_style("toolbar_tool", &[]);
    (t.size[1] + t.padding * 2.0) * d
}

impl Toolbar {
    /// 开着哪个弹出块（截图用）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn open(&mut self, t: InkTool) {
        self.open = Some(t);
    }

    /// 截图用：小纸里的调色板展开。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn expand(&mut self, theme: &Theme, sk: &Sketcher) {
        self.pop.expand(theme, sk);
    }

    /// 截图用："⋯"的菜单开着。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn show_more(&mut self) {
        self.more_asked = true;
    }

    /// 截图用：当前卡面是 face，卡面菜单开着（先摆过一帧，才有"卡片"钮的位置）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn show_cards(&mut self, theme: &Theme, face: Option<&str>) {
        self.face = face.map(String::from);
        self.open_cards(theme);
    }

    /// 截图用：上一帧"卡片"钮的位置（指针停上去出名字签）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn card_at(&self) -> Rect {
        self.card_at
    }

    /// 上一帧条角上待整理数的位置（拖动白板卡片松在这里即可收回收集盒）。
    pub fn inbox_at(&self) -> Rect {
        self.inbox_at
    }

    /// 新建的卡写什么样式覆盖（工具条"卡片"钮和快捷键 N 共用）。
    pub fn card_style(&self, theme: &Theme) -> Option<String> {
        style_of(theme, self.face.as_deref())
    }

    /// 在白板上按下：卡面菜单、"⋯"菜单及笔刷 / 贴纸 / 橡皮擦浮窗全部收起（点空白处收起）。
    /// 工具条上是否开着弹出层（笔刷/贴纸/橡皮擦调色小纸、"⋯"工具菜单或卡面选择菜单），供 Esc 分层收起。
    pub fn has_popup(&self) -> bool {
        self.open.is_some() || self.more.is_some() || self.cards.is_some()
    }

    pub fn dismiss(&mut self) {
        self.cards = None;
        self.more = None;
        self.more_asked = false;
        self.open = None;
        self.pop.close();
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
        let faces: Vec<Option<String>> = theme.float_bar.faces.iter().enumerate().map(|(k, n)| (k > 0).then(|| n.clone())).collect();
        // 每行前面一小块那种卡面的真样子（同白板上新建出来的卡一个画法），不再八行同一个卡图标。
        let looks = faces
            .iter()
            .map(|f| {
                let patch = style_of(theme, f.as_deref()).and_then(|t| theme.parse_patch(&t).ok());
                theme.look(Lod::Card, "note", &[], patch.as_ref(), None, &[]).style
            })
            .collect();
        let rows = theme
            .float_bar
            .faces
            .iter()
            .zip(faces)
            .map(|(n, face)| {
                let selected = face == self.face;
                Row { act: face, icon: None, label: theme.toolbar.faces.get(n).cloned().unwrap_or_default(), selected }
            })
            .collect();
        let mut m = PopMenu::new("toolbar_cards");
        m.open(self.menu_at, column(rows), None, ());
        m.faces(looks);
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
        let r = layers::toolbar(theme, a.area, [w, height(theme, d)], d, a.rise);
        ui.surface(id("bg"), r, "toolbar");
        let at = |k: usize| {
            let x = r[0] + pad + k as f32 * (btn[0] + pad) + if k >= tools { rule } else { 0.0 };
            [x, r[1] + pad, x + btn[0], r[1] + pad + btn[1]]
        };
        let on = |t: InkTool| Flags { selected: sk.tool == t, disabled: false };
        ui.tool_button(id("select"), at(0), Icon::Pointer, "toolbar_tool", "toolbar_tint", on(InkTool::Select));
        let sample_box = centered(at(2), ui.size("icon"));
        let brush = sample(theme, &sk.brush, sk.color.as_deref(), sk.pen.size(&sk.brush, theme), sk.pen.alpha(&sk.brush, theme), sample_box, d, 0);
        ui.stroke_button(id("brush"), at(2), "toolbar_tool", brush, on(InkTool::Brush));
        ui.icon_button_as(id("text"), at(3), Icon::Text, "toolbar_tool", on(InkTool::Text));
        let fill = self.card_fill(theme);
        self.card_at = at(1);
        ui.filled_button(id("card"), at(1), Icon::Card, "toolbar_tool", Some(fill), Flags { selected: self.cards.is_some() || sk.tool == InkTool::Card, disabled: false });
        ui.icon_button_as(id("board"), at(4), Icon::Board, "toolbar_tool", on(InkTool::Board));
        let x = at(tools)[0] - rule / 2.0 - pad / 2.0;
        ui.divider([x, r[1] + pad * 2.0, x, r[3] - pad * 2.0]);
        ui.icon_button_as(id("undo"), at(tools), Icon::Undo, "toolbar_glyph", Flags::default());
        let in_more = MORE.iter().any(|(t, ..)| *t == Item::Tool(sk.tool));
        ui.icon_button_as(id("more"), at(tools + 1), Icon::More, "toolbar_glyph", Flags { selected: self.more.is_some() || in_more, disabled: false });
        // 收集盒没有钮：待整理数的小胶囊挂在条的左上角外沿，轻点叫出 / 收起托盘；没有待整理且没在拖卡就不画（拖卡时画空胶囊当落点）。
        let gap = theme.ui_style("toolbar_note", &[]).padding * d;
        self.inbox_at = [0.0; 4];
        if a.waiting > 0 || a.dragging {
            let b = theme.ui_style("toolbar_badge", &[]);
            let corner = [r[0] + b.padding * d * 2.0, r[1] - b.size[1] * d / 2.0 - b.padding * d];
            self.inbox_at = ui.badge(id("inbox"), corner, &if a.waiting > 0 { a.waiting.to_string() } else { String::new() }, "toolbar_badge", &mut self.measure);
            let tag = [(self.inbox_at[0] + self.inbox_at[2]) / 2.0, self.inbox_at[1] - gap];
            ui.hover_tag(id("inbox_tag"), self.inbox_at, tag, theme.toolbar.tag("inbox"), "toolbar_tag", &mut self.measure);
        }
        ui.claim(r);
        // 名字签坐在条上方 gap 处；那行字再往上隔一层签高。
        self.menu_at = [self.card_at[0], r[1] - gap, self.card_at[0], r[1] - gap];
        // "⋯"菜单右边和条对齐、落在条上方（放不下的翻转夹紧由 PopMenu 管）。
        let x = r[2] - ui.size("board_menu")[0];
        self.more_at = [x, r[1] - gap, x, r[1] - gap];
        for (k, name) in TOOLS.iter().chain(TAIL.iter()).enumerate() {
            let c = at(k);
            ui.hover_tag(id(name), c, [(c[0] + c[2]) / 2.0, r[1] - gap], theme.toolbar.tag(name), "toolbar_tag", &mut self.measure);
        }
        if let Some(t) = self.open.filter(|t| *t == sk.tool) {
            _ = self.pop.frame(ui, theme, r, d, t, sk);
        } else if std::mem::take(&mut self.more_asked) {
            self.open_more(theme, sk);
        }
        // 菜单自己管点外面收起；点外面收掉的那一帧它还占着平面，点不穿。
        if let Some(m) = &mut self.more {
            m.frame(ui, theme, d, a.area);
        }
        if let Some(m) = &mut self.cards {
            m.frame(ui, theme, d, a.area);
        }
        self.more = self.more.take().filter(PopMenu::is_open);
        self.cards = self.cards.take().filter(PopMenu::is_open);
    }

    /// "⋯"菜单：一行一项（图标 + 名字），当前工具那行垫底。
    fn open_more(&mut self, theme: &Theme, sk: &Sketcher) {
        let rows = MORE.iter().map(|(t, icon, key)| Row { act: *t, icon: Some(*icon), label: theme.toolbar.tag(key).to_string(), selected: *t == Item::Tool(sk.tool) }).collect();
        let mut m = PopMenu::new("toolbar_more");
        m.open(self.more_at, column(rows), None, ());
        self.more = Some(m);
    }

    /// 换成工具 t：贴纸选中时立刻展开贴纸选单；画笔、橡皮擦已是当前工具时开关小纸，别的收起小纸。
    fn pick(&mut self, t: InkTool, sk: &Sketcher) -> Intent {
        self.open = if t == InkTool::Deco {
            Some(InkTool::Deco)
        } else if POPS.contains(&t) && sk.tool == t && self.open != Some(t) {
            Some(t)
        } else {
            None
        };
        self.pop.close();
        self.more = None;
        Intent::Pen(Pick::Tool(t))
    }

    /// 点了"卡片"钮：菜单开着就收起；已拿着卡片工具，开卡面菜单；否则拿起卡片工具。
    fn card(&mut self, theme: &Theme, sk: &Sketcher) -> Option<Intent> {
        if self.cards.take().is_some() {
            self.more = None;
            return None;
        }
        if sk.tool == InkTool::Card {
            (self.more, self.open) = (None, None);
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
        if let Some((item, ())) = self.more.as_mut().and_then(|m| m.handle(events)) {
            return Some(match item {
                Item::Tool(tool) => self.pick(tool, sk),
                Item::Portal | Item::Attach => {
                    self.dismiss();
                    Intent::Board(if item == Item::Portal { Act::Portal } else { Act::Attach })
                }
            });
        }
        events.iter().find_map(|e| {
            if let Event::Clicked(i) = *e {
                let place = [("card", InkTool::Card), ("text", InkTool::Text), ("board", InkTool::Board)];
                if let Some(&(name, tool)) = place.iter().find(|(n, _)| i == id(n)) {
                    let double = self.last_tap.take().is_some_and(|(n, t)| n == name && t.elapsed() <= crate::interact::DOUBLE_CLICK);
                    if double {
                        (self.cards, self.more, self.open) = (None, None, None);
                        return Some(Intent::Keep(tool));
                    }
                    self.last_tap = Some((name, std::time::Instant::now()));
                }
                if i == id("card") {
                    return self.card(theme, sk);
                }
                // 点了条上别的钮：卡面菜单收起。
                if TOOLS.iter().chain(TAIL.iter()).any(|n| i == id(n)) {
                    self.cards = None;
                }
                if i == id("text") {
                    return Some(self.pick(InkTool::Text, sk));
                }
                if i == id("board") {
                    return Some(self.pick(InkTool::Board, sk));
                }
                if i == id("select") {
                    return Some(self.pick(InkTool::Select, sk));
                }
                if i == id("brush") {
                    return Some(self.pick(InkTool::Brush, sk));
                }
                if i == id("more") {
                    (self.more_asked, self.more) = (self.more.is_none(), None);
                    self.open = None;
                    return None;
                }
                let act = [("inbox", Act::Tray), ("undo", Act::Undo)];
                if let Some((_, it)) = act.into_iter().find(|(n, _)| i == id(n)) {
                    self.dismiss();
                    return Some(Intent::Board(it));
                }
            }
            self.open.and_then(|t| self.pop.handle(e, theme, t, sk)).map(Intent::Pen)
        })
    }
}
