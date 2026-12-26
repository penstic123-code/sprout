//! 白板底部居中的工具条（kb-ui 画，ui-redesign.md「白板」、design/ink.md「工具条」）：一条浮起的纸，
//! 默认 选取 · 卡片 · 画笔 · 文字 · 白板 ｜ 收集盒 · 撤销 · ⋯（上哪些、什么顺序是用户的摆法，toolbar_set.rs `Layout`，存设置 `[toolbar] bar`）。钮只有图标，指针停一会儿钮上方出它的名字（kb-ui `hover_tag`，名字在主题 `[toolbar] tags`）。
//! "⋯"里是没上条的：默认是橡皮擦、贴纸、套索、表格（工具），传送门、附件（一次性的事），再加"自定义"，点开在条上方出一张小菜单。
//! 自定义：点"自定义"进编辑态，条尾变成"恢复默认"和"完成"，条上方多一张备选架放没上条的；点条上的钮收回"⋯"，点备选架里的上条（放条尾），拖条上的钮排序；
//! 点完成、Esc、点条外都收起编辑态。每一步都立刻存设置，随时能收回、能恢复默认。
//! 当前工具：选取的箭头涂黄（`[ui.toolbar_tint]`），画笔钮画的是当前画笔自己的一小段样条（带当前颜色、粗细、透明度），
//! "⋯"里的工具是当前工具时"⋯"垫底。画笔、贴纸、橡皮擦已选中时再点一次（"⋯"里再选一次），上方弹出一张浮起的小纸（ink_pop.rs）。
//! "卡片"、"文字"是"放一个"的工具（和画笔同一套当前工具 `Sketcher.tool`）：点钮拿在手里（钮垫底、指针变十字），在白板上点一下（没拖）才建，
//! 建完回到选取，Esc 或点"选取"放下（建的地方见 canvas.rs `release`、nav.rs `escape`）。已拿着"卡片"时再点，弹出卡面菜单（名单是 `[float_bar] faces`，
//! 名字在 `[toolbar] faces`；pop_menu.rs），选中的卡面用于之后新建的卡（快捷键 N 也是，N 照旧直接建在光标处），钮上卡片图标的淡彩垫这种卡面的底色。
//! "白板"：有选中把它们收进新框。"收集盒"：常驻在竖线右侧（同快捷键 I，叫出 / 收起托盘；拖着白板卡片放到这颗钮上松手即可收回收集盒）。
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
    toolbar_set::{ENTRIES, Item, Layout, entry},
};

/// 已选中时再点一次弹出小纸的工具。
const POPS: [InkTool; 3] = [InkTool::Brush, InkTool::Deco, InkTool::Eraser];
/// "⋯"菜单里的一行：做一个工具条名单里的项，或叫出托盘、进自定义。
#[derive(Clone, Copy, PartialEq)]
enum MenuAct {
    Do(Item),
    Custom,
}
/// 便签卡面：新建时还要带上新建便签的颜色（[global] sticky），和以前的便签钮一样黄。
const STICKY: &str = "sticky";

pub enum Intent {
    /// 手绘工具这边的（换工具、小纸里的），交给 sketch.rs。
    Pen(Pick),
    /// 白板上的事（要整个 Cx，intents.rs 做）。
    Board(Act),
    /// 自定义改了条上的摆法：要存的名字单（intents.rs 写进设置）。
    Layout(Vec<String>),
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
    /// 托盘升起了几成（条坐在它上面）。
    pub rise: f32,
    /// 正拖着白板卡：指针移到"收集盒"钮上时高亮提示可以松手收回。
    pub dragging: bool,
}

#[derive(Default)]
pub struct Toolbar {
    /// 弹出块开着：画笔、贴纸或橡皮擦的。
    open: Option<InkTool>,
    pop: InkPop,
    /// "⋯"的菜单（一行一个工具）；more_asked：这一帧要开它（点了钮 / 截图），下一次摆条时按当时的条位置开。
    more: Option<PopMenu<MenuAct, ()>>,
    more_asked: bool,
    /// "卡片"钮的卡面菜单：一行一种卡面，点了是它的名字（None = 名单第一格，默认卡，不写样式）。
    cards: Option<PopMenu<Option<String>, ()>>,
    /// 新建的卡用哪种卡面（None = 默认卡）。
    face: Option<String>,
    /// 条上的摆法；edit：自定义编辑态开着；dirty：这一帧拖动排完了，handle 要把新摆法交出去存。
    layout: Layout,
    edit: Option<Edit>,
    dirty: bool,
    /// 这一帧"卡片"钮的位置；"收集盒"钮的位置（如果在条上，白板拖卡进收集盒的落点；不在条上是空矩形）；卡面菜单的锚。
    card_at: Rect,
    inbox_at: Rect,
    menu_at: Rect,
    more_at: Rect,
    /// 钮上卡片图标垫的底色：按（主题版本，卡面）记住，不每帧合样式。
    fill: Option<(u64, Option<String>, Color)>,
    /// 上一次点的"放一个"钮和时刻：同一颗钮 [`DOUBLE_CLICK`] 内再点一下就是连放。
    last_tap: Option<(&'static str, std::time::Instant)>,
    measure: Measure,
    /// 从工具条拖出创建工具（卡片 / 文字 / 白板 / 表格）到白板松手。
    drag_create: Option<InkTool>,
    drop_create: Option<(InkTool, [f32; 2])>,
    /// 摆条时每帧都要的几个列表：留着容量反复用，不每帧分配。
    scratch: Scratch,
}

/// `frame` 的草稿本：条上依次是哪些钮、每颗钮的位置、备选架上的钮和位置。
#[derive(Default)]
struct Scratch {
    order: Vec<&'static str>,
    cells: Vec<Rect>,
    rest: Vec<&'static str>,
    shelf: Vec<(&'static str, Rect)>,
}

/// 自定义编辑态：上一帧条上每颗钮的位置（拖动排序按它找落点）、正拖的钮、这一帧是不是刚拖完松手（松手那下的点击不算收回）。
#[derive(Default)]
struct Edit {
    slots: Vec<(&'static str, Rect)>,
    drag: Option<Drag>,
    swallow: bool,
}

struct Drag {
    key: &'static str,
    start: [f32; 2],
    moved: bool,
}

fn id(name: &str) -> UiId {
    UiId::new("toolbar").part(name)
}

/// 自定义时备选架里那颗钮的 id（和条上同名钮分开）。
fn shelf_id(name: &str) -> UiId {
    UiId::new("toolbar").part("shelf").part(name)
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

    /// 截图用：自定义编辑态开着。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn show_edit(&mut self) {
        self.edit = Some(Edit::default());
    }

    /// 白板开机 / 设置读回来：条上的摆法（编辑中不换，免得还在路上的旧回复把手上的改动冲掉）。
    pub fn set_layout(&mut self, keys: Option<&[String]>) {
        if self.edit.is_none() {
            self.layout = Layout::read(keys);
        }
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

    /// 上一帧"收集盒"钮的位置（如果在条上，拖动白板卡片松在这里即可收回收集盒；不在条上时是空矩形）。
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
        self.open.is_some() || self.more.is_some() || self.cards.is_some() || self.edit.is_some()
    }

    /// 贴纸选单开着（选贴纸工具时自动弹开，还没选）：这时点白板只是收起它，不贴。
    pub fn picking_deco(&self) -> bool {
        self.open == Some(InkTool::Deco)
    }

    /// 取走这一帧从工具条拖出落到白板的创建手势。
    pub fn take_drop(&mut self) -> Option<(InkTool, [f32; 2])> {
        self.drop_create.take()
    }

    pub fn dismiss(&mut self) {
        self.drag_create = None;
        self.edit = None;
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

    /// 拖动排序（编辑态，每帧开头）：按下在条上某颗钮里、挪过一小段就算拖，之后钮跟着指针换格（直接改摆法，松手那帧才存）。
    fn drag_step(&mut self, ui: &Ui, d: f32) {
        let Some(edit) = &mut self.edit else { return };
        let (inp, p) = (ui.input(), ui.input().pointer);
        edit.swallow = false;
        if inp.pressed {
            edit.drag = p.and_then(|p| edit.slots.iter().find(|(_, r)| kb_ui::geom::contains(*r, p)).map(|(k, _)| Drag { key: k, start: p, moved: false }));
        }
        if let (Some(g), Some(p), true) = (&mut edit.drag, p, inp.down) {
            g.moved |= (p[0] - g.start[0]).hypot(p[1] - g.start[1]) > crate::interact::DOUBLE_SLOP as f32 * d;
            let near = edit.slots.iter().enumerate().min_by(|a, b| (kb_ui::geom::centre(a.1.1)[0] - p[0]).abs().total_cmp(&(kb_ui::geom::centre(b.1.1)[0] - p[0]).abs()));
            if let (true, Some((to, _))) = (g.moved, near) {
                self.layout.move_to(g.key, to);
            }
        }
        if inp.released
            && let Some(g) = edit.drag.take()
        {
            edit.swallow = g.moved;
            self.dirty |= g.moved;
        }
    }

    /// 摆一颗钮（条上和备选架同一个画法）：选取涂黄、画笔画当前笔的样条、卡片垫卡面底色，其余是图标；cell 是它的格子。
    #[allow(clippy::too_many_arguments)]
    fn button(&mut self, ui: &mut Ui, theme: &Theme, sk: &Sketcher, d: f32, key: &str, at: UiId, cell: Rect, dragging: bool) {
        let edit = self.edit.is_some();
        let on = |t: InkTool| Flags { selected: !edit && sk.tool == t, disabled: false };
        match key {
            "select" => ui.tool_button(at, cell, Icon::Pointer, "toolbar_tool", "toolbar_tint", on(InkTool::Select)),
            "brush" => {
                let sample_box = centered(cell, ui.size("icon"));
                let brush = sample(theme, &sk.brush, sk.color.as_deref(), sk.pen.size(&sk.brush, theme), sk.pen.alpha(&sk.brush, theme), sample_box, d, 0);
                ui.stroke_button(at, cell, "toolbar_tool", brush, on(InkTool::Brush));
            }
            "card" => {
                let fill = self.card_fill(theme);
                self.card_at = cell;
                ui.filled_button(at, cell, Icon::Card, "toolbar_tool", Some(fill), Flags { selected: !edit && (self.cards.is_some() || sk.tool == InkTool::Card), disabled: false });
            }
            "more" => {
                let in_more = self.layout.rest().any(|e| e.item == Item::Tool(sk.tool));
                ui.icon_button_as(at, cell, Icon::More, "toolbar_glyph", Flags { selected: self.more.is_some() || in_more, disabled: false });
            }
            "reset" => ui.icon_button_as(at, cell, Icon::Reset, "toolbar_glyph", Flags::default()),
            "done" => ui.icon_button_as(at, cell, Icon::Check, "toolbar_glyph", Flags::default()),
            _ => {
                let Some(e) = entry(key) else { return };
                let drop_hover = dragging && e.item == Item::Inbox && ui.input().pointer.is_some_and(|p| kb_ui::geom::contains(cell, p));
                let selected = !edit && (matches!(e.item, Item::Tool(t) if t == sk.tool) || drop_hover);
                ui.icon_button_as(at, cell, e.icon, if e.glyph { "toolbar_glyph" } else { "toolbar_tool" }, Flags { selected, disabled: false });
            }
        }
    }

    /// 摆工具条、开着的小纸或菜单、悬停的名字签；占的地方都登记进命中表。
    /// 条上依次是：选取、摆法里的工具、尾巴（"⋯"；编辑态是"恢复默认"和"完成"）；竖线画在最后一串字形钮（收集盒、撤销、"⋯"）前面。
    pub fn frame(&mut self, ui: &mut Ui, a: &In) {
        let (theme, d, sk) = (a.theme, a.d, a.sk);
        self.drag_step(ui, d);
        let btn = ui.size("toolbar_tool");
        let pad = theme.ui_style("toolbar_tool", &[]).padding * d;
        let tail: &[&'static str] = if self.edit.is_some() { &["reset", "done"] } else { &["more"] };
        let mut sc = std::mem::take(&mut self.scratch);
        let Scratch { order, cells, rest, shelf } = &mut sc;
        order.clear();
        order.extend(std::iter::once("select").chain(self.layout.bar().iter().copied()).chain(tail.iter().copied()));
        let n = order.len();
        // 一道竖线（两边各留一份空）：最后一串字形钮之前。
        let rule = pad * 2.0;
        let glyphs = order[1..].iter().rev().take_while(|k| entry(k).is_none_or(|e| e.glyph)).count();
        let split = n - glyphs;
        let w = pad + n as f32 * (btn[0] + pad) + rule;
        let r = layers::toolbar(theme, a.area, [w, height(theme, d)], d, a.rise);
        ui.surface(id("bg"), r, "toolbar");
        let at = |k: usize| {
            let x = r[0] + pad + k as f32 * (btn[0] + pad) + if k >= split { rule } else { 0.0 };
            [x, r[1] + pad, x + btn[0], r[1] + pad + btn[1]]
        };
        self.card_at = [0.0; 4];
        self.inbox_at = [0.0; 4];
        cells.clear();
        cells.extend((0..n).map(at));
        for (key, cell) in order.iter().zip(cells.iter()) {
            if *key == "inbox" {
                self.inbox_at = *cell;
            }
            self.button(ui, theme, sk, d, key, id(key), *cell, a.dragging);
        }
        let (pressed, down, released, pointer) = {
            let inp = ui.input();
            (inp.pressed, inp.down, inp.released, inp.pointer)
        };
        if self.edit.is_some() || self.cards.is_some() || self.more.is_some() {
            self.drag_create = None;
        } else {
            if pressed && let Some(p) = pointer {
                self.drag_create = order
                    .iter()
                    .zip(cells.iter())
                    .find(|(_, cell)| kb_ui::geom::contains(**cell, p))
                    .and_then(|(key, _)| match *key {
                        "card" => Some(InkTool::Card),
                        "text" => Some(InkTool::Text),
                        "board" => Some(InkTool::Board),
                        "sheet" => Some(InkTool::Sheet),
                        _ => None,
                    });
            }
            if let Some(tool) = self.drag_create {
                if down && let Some(p) = pointer && !kb_ui::geom::contains(r, p) {
                    ui.cursor_hold(kb_ui::Cursor::Grabbing);
                }
                if released {
                    self.drag_create = None;
                    if let Some(p) = pointer
                        && !kb_ui::geom::contains(r, p)
                        && kb_ui::geom::contains(a.area, p)
                    {
                        self.cards = None;
                        self.more = None;
                        self.open = None;
                        self.drop_create = Some((tool, p));
                    }
                }
            }
        }
        let x = at(split)[0] - rule / 2.0 - pad / 2.0;
        ui.divider([x, r[1] + pad * 2.0, x, r[3] - pad * 2.0]);
        // 编辑态：条上方一张备选架放没上条的，点一颗就上条。
        let (mut top, mut bounds) = (r[1], r);
        shelf.clear();
        if self.edit.is_some() {
            rest.clear();
            rest.extend(self.layout.rest().map(|e| e.key));
            if !rest.is_empty() {
                let sw = pad + rest.len() as f32 * (btn[0] + pad);
                let (cx, h) = ((r[0] + r[2]) / 2.0, r[3] - r[1]);
                let edge = theme.ui_style("toolbar", &[]).padding * d;
                let sr = [cx - sw / 2.0, r[1] - edge - h, cx + sw / 2.0, r[1] - edge];
                ui.surface(id("shelf_bg"), sr, "toolbar");
                for (j, &key) in rest.iter().enumerate() {
                    let x = sr[0] + pad + j as f32 * (btn[0] + pad);
                    let cell = [x, sr[1] + pad, x + btn[0], sr[1] + pad + btn[1]];
                    self.button(ui, theme, sk, d, key, shelf_id(key), cell, false);
                    shelf.push((key, cell));
                }
                top = sr[1];
                bounds = [bounds[0].min(sr[0]), sr[1], bounds[2].max(sr[2]), r[3]];
            }
        }
        let gap = theme.ui_style("toolbar_note", &[]).padding * d;
        // 名字签坐在最上面那张纸上方 gap 处。
        self.menu_at = [self.card_at[0], r[1] - gap, self.card_at[0], r[1] - gap];
        // "⋯"菜单右边和条对齐、落在条上方（放不下的翻转夹紧由 PopMenu 管）。
        let x = r[2] - ui.size("board_menu")[0];
        self.more_at = [x, r[1] - gap, x, r[1] - gap];
        for (key, cell) in order.iter().zip(cells.iter()) {
            ui.hover_tag(id(key), *cell, [(cell[0] + cell[2]) / 2.0, top - gap], theme.toolbar.tag(key), "toolbar_tag", &mut self.measure);
        }
        for (key, cell) in shelf.iter() {
            ui.hover_tag(shelf_id(key), *cell, [(cell[0] + cell[2]) / 2.0, top - gap], theme.toolbar.tag(key), "toolbar_tag", &mut self.measure);
        }
        if let Some(edit) = &mut self.edit {
            edit.slots.clear();
            edit.slots.extend(order.iter().zip(cells.iter()).filter(|(k, _)| **k != "select" && entry(k).is_some()).map(|(k, c)| (*k, *c)));
            if ui.pressed_outside(bounds) {
                self.edit = None;
            }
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
        self.scratch = sc;
    }

    /// "⋯"菜单：没上条的工具一行一项（图标 + 名字），当前工具那行垫底；末尾是自定义。
    fn open_more(&mut self, theme: &Theme, sk: &Sketcher) {
        let row = |act, icon, key: &str, selected| Row { act, icon: Some(icon), label: theme.toolbar.tag(key).to_string(), selected };
        let mut rows: Vec<_> = self.layout.rest().map(|e| row(MenuAct::Do(e.item), e.icon, e.key, e.item == Item::Tool(sk.tool))).collect();
        rows.push(row(MenuAct::Custom, Icon::Settings, "custom", false));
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

    /// 做一项：工具就换过去，一次性的事交给白板。
    fn run(&mut self, item: Item, sk: &Sketcher) -> Intent {
        let act = match item {
            Item::Tool(t) => return self.pick(t, sk),
            Item::Inbox => Act::Tray,
            Item::Portal => Act::Portal,
            Item::Attach => Act::Attach,
            Item::Undo => Act::Undo,
        };
        self.dismiss();
        Intent::Board(act)
    }

    /// 自定义编辑态里点了什么：完成、恢复默认、条上的钮收回"⋯"、备选架里的上条。
    fn edit_click(&mut self, i: UiId) -> Option<Intent> {
        if i == id("done") {
            self.edit = None;
            return None;
        }
        if i == id("reset") {
            self.layout = Layout::default();
        } else if let Some(e) = ENTRIES.iter().find(|e| i == id(e.key) || i == shelf_id(e.key)) {
            if self.layout.has(e.key) {
                self.layout.unpin(e.key);
            } else {
                self.layout.pin(e.key);
            }
        } else {
            return None;
        }
        Some(Intent::Layout(self.layout.keys()))
    }

    /// 这一帧点了什么。小纸里的事交给 ink_pop；卡面菜单里点了一行就记下卡面（卡片工具还拿着）。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, sk: &Sketcher) -> Option<Intent> {
        if std::mem::take(&mut self.dirty) {
            return Some(Intent::Layout(self.layout.keys()));
        }
        if let Some(edit) = &self.edit {
            let swallow = edit.swallow;
            return events.iter().find_map(|e| match *e {
                Event::Clicked(i) if !swallow => self.edit_click(i),
                _ => None,
            });
        }
        if let Some((face, ())) = self.cards.as_mut().and_then(|m| m.handle(events)) {
            (self.face, self.cards) = (face, None);
            return None;
        }
        if let Some((act, ())) = self.more.as_mut().and_then(|m| m.handle(events)) {
            return match act {
                MenuAct::Do(item) => Some(self.run(item, sk)),
                MenuAct::Custom => {
                    self.dismiss();
                    self.edit = Some(Edit::default());
                    None
                }
            };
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
                if i == id("more") {
                    (self.more_asked, self.more) = (self.more.is_none(), None);
                    (self.open, self.cards) = (None, None);
                    return None;
                }
                if i == id("select") {
                    self.cards = None;
                    return Some(self.pick(InkTool::Select, sk));
                }
                if let Some(e) = self.layout.bar().iter().filter_map(|k| entry(k)).find(|e| i == id(e.key)) {
                    self.cards = None;
                    return Some(self.run(e.item, sk));
                }
            }
            let pick = self.open.and_then(|t| self.pop.handle(e, theme, t, sk));
            // 选好一枚贴纸，选单收起，接着点白板就贴。
            if matches!(pick, Some(Pick::Deco(_))) {
                self.open = None;
            }
            pick.map(Intent::Pen)
        })
    }
}
