//! 白板底部居中的工具条（kb-ui 画，ui-redesign.md「白板」、design/ink.md「工具条」）：一条浮起的纸，
//! 选取 · 画笔 · 文字 · 便签 · 框 · 图片 ｜ 撤销 · ⋯。"⋯"里是少用的手绘工具（贴纸、橡皮擦、套索），点开在条上方出一张小菜单。
//! 当前工具：选取的箭头涂黄（`[ui.toolbar_tint]`），画笔钮画的是当前画笔自己的一小段样条（带当前颜色、粗细、透明度），
//! "⋯"里的工具是当前工具时"⋯"垫底。画笔、贴纸、橡皮擦已选中时再点一次（"⋯"里再选一次），上方弹出一张浮起的小纸（ink_pop.rs）。
//! 条上方一枚当前工具名的小签，再上面一行"区域名 · n 张"（视野中心落在哪块展开的区域）；远看、小纸或菜单开着时不出。
//! 条放在哪只在 layers.rs `toolbar` 定。只摆控件、把点了什么变成意图；手势在 sketch.rs，建东西走 canvas.rs / drop_in.rs / ops.rs。
//! 只在白板上：沉浸编辑页的笔条是 page_pen.rs（同一张小纸 ink_pop.rs、同一份 Sketcher）。

use kb_domain::{Id, Snapshot};
use kb_scene::{draw::Rect, ui::InkTool};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Measure as _, Ui, font_of, id::Id as UiId};

use crate::{
    ink_pop::{InkPop, Pick, sample},
    layers,
    measure::Measure,
    sketch::Sketcher,
};

/// 已选中时再点一次弹出小纸的工具。
const POPS: [InkTool; 3] = [InkTool::Brush, InkTool::Deco, InkTool::Eraser];
/// "⋯"里的工具（顺序就是菜单顺序）。
const MORE: [(InkTool, Icon, &str); 3] = [(InkTool::Deco, Icon::Deco, "贴纸"), (InkTool::Eraser, Icon::Eraser, "橡皮擦"), (InkTool::Lasso, Icon::Lasso, "套索")];

/// 工具名（条上方的小签）。
fn name(t: InkTool) -> &'static str {
    match t {
        InkTool::Select => "选取",
        InkTool::Brush => "画笔",
        InkTool::Deco => "贴纸",
        InkTool::Eraser => "橡皮擦",
        InkTool::Lasso => "套索",
    }
}

pub enum Intent {
    /// 手绘工具这边的（换工具、小纸里的），交给 sketch.rs。
    Pen(Pick),
    /// 白板上的事（要整个 Cx，intents.rs 做）。
    Board(Act),
}

pub enum Act {
    /// 在白板露出来的中间放一段自由文字。
    NewText,
    /// 新建便签（和快捷键 N 同一件事）。
    Sticky,
    /// 把选中的卡收进一个新框。
    Frame,
    /// 选图片放上白板。
    Image,
    Undo,
}

/// 这一帧工具条要的（都只读）。
pub struct In<'a> {
    pub theme: &'a Theme,
    /// 白板露出来的那块（layers.rs `board_area`）。
    pub area: Rect,
    pub d: f32,
    pub sk: &'a Sketcher,
    /// 有选中的卡（"框"才能点）。
    pub selected: bool,
    /// 远看：小签和那行字退下。
    pub far: bool,
    /// "区域名 · n 张"那一行（`note` 算好）。
    pub note: Option<&'a str>,
}

#[derive(Default)]
pub struct Toolbar {
    /// 弹出块开着：画笔、贴纸或橡皮擦的。
    open: Option<InkTool>,
    pop: InkPop,
    /// "⋯"的菜单开着。
    more: bool,
    measure: Measure,
    /// "区域名 · n 张"：按（快照版本，区域）记住，不每帧扫一遍实例。
    note: Option<(u64, Id, String)>,
}

fn id(name: &str) -> UiId {
    UiId::new("toolbar").part(name)
}

/// 在格子正中取一个 size 大的盒子。
fn centered(cell: Rect, size: [f32; 2]) -> Rect {
    let (cx, cy) = ((cell[0] + cell[2]) / 2.0, (cell[1] + cell[3]) / 2.0);
    [cx - size[0] / 2.0, cy - size[1] / 2.0, cx + size[0] / 2.0, cy + size[1] / 2.0]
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

    /// 框 frame（展开的区域的实例）的"名字 · n 张"；没有就是 None。
    pub fn note(&mut self, snap: &Snapshot, frame: Option<Id>) -> Option<String> {
        let f = frame?;
        if !matches!(&self.note, Some((rev, at, _)) if *rev == snap.rev && *at == f) {
            // 扫一遍就够（换了版本或区域才重算）：同时找框本身和数它的子项。
            let title = snap.instances.iter().find(|i| i.id == f).and_then(|i| snap.nodes.get(&i.node)).map(|n| n.title.clone()).unwrap_or_default();
            let n = snap.instances.iter().filter(|i| i.parent == Some(f)).count();
            self.note = Some((snap.rev, f, format!("{title} · {n} 张")));
        }
        self.note.as_ref().map(|(_, _, s)| s.clone())
    }

    /// 摆工具条、它上方的小签和那行字、开着的小纸或菜单；占的地方都登记进命中表。
    pub fn frame(&mut self, ui: &mut Ui, a: &In) {
        let (theme, d, sk) = (a.theme, a.d, a.sk);
        let btn = ui.size("toolbar_tool");
        let pad = theme.ui_style("toolbar_tool", &[]).padding * d;
        // 六颗工具，一道竖线（两边各留一份空），撤销和"⋯"两颗。
        let (tools, tail) = (6, 2);
        let rule = pad * 2.0;
        let w = pad + (tools + tail) as f32 * (btn[0] + pad) + rule;
        let r = layers::toolbar(theme, a.area, [w, btn[1] + pad * 2.0], d);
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
        ui.icon_button_as(id("text"), at(2), Icon::Text, "toolbar_tool", Flags::default());
        ui.icon_button_as(id("sticky"), at(3), Icon::Sticky, "toolbar_tool", Flags::default());
        ui.icon_button_as(id("frame"), at(4), Icon::Frame, "toolbar_tool", Flags { selected: false, disabled: !a.selected });
        ui.icon_button_as(id("image"), at(5), Icon::Image, "toolbar_tool", Flags::default());
        let x = at(tools)[0] - rule / 2.0 - pad / 2.0;
        ui.divider([x, r[1] + pad * 2.0, x, r[3] - pad * 2.0]);
        ui.icon_button_as(id("undo"), at(tools), Icon::Undo, "toolbar_glyph", Flags::default());
        let in_more = MORE.iter().any(|(t, ..)| *t == sk.tool);
        ui.icon_button_as(id("more"), at(tools + 1), Icon::More, "toolbar_glyph", Flags { selected: self.more || in_more, disabled: false });
        ui.claim(r);
        if let Some(t) = self.open.filter(|t| *t == sk.tool) {
            _ = self.pop.frame(ui, theme, r, d, t, sk);
        } else if self.more {
            self.menu(ui, theme, r, d, sk);
        } else if !a.far {
            self.tags(ui, theme, r, d, name(sk.tool), a.note);
        }
    }

    /// 条上方：当前工具名的小签（纸 + 浮起），再上面一行"区域名 · n 张"。都水平居中、不可点。
    fn tags(&mut self, ui: &mut Ui, theme: &Theme, bar: Rect, d: f32, tool: &str, note: Option<&str>) {
        let (ts, ns) = (theme.ui_style("toolbar_tag", &[]), theme.ui_style("toolbar_note", &[]));
        let gap = ns.padding * d;
        let mid = (bar[0] + bar[2]) / 2.0;
        let measure = &mut self.measure;
        let mut width = |s: &kb_theme::NodeStyle, text: &str| (measure.width(text, font_of(&s.title, &theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d).ceil();
        // label 的字左边留 padding：框宽 = 字宽 + 两份，字就居中。
        let tw = width(&ts, tool) + ts.padding * d * 2.0;
        let tag = [mid - tw / 2.0, bar[1] - gap - ts.size[1] * d, mid + tw / 2.0, bar[1] - gap];
        ui.surface(id("tag"), tag, "toolbar_tag");
        ui.label(tag, tool, "toolbar_tag");
        if let Some(text) = note {
            // 这一行的 padding 也是 label 左边留的空：两边各加一份，字才居中、不被截。
            let nw = width(&ns, text) + gap * 2.0;
            ui.label([mid - nw / 2.0, tag[1] - gap - ns.size[1] * d, mid + nw / 2.0, tag[1] - gap], text, "toolbar_note");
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
        for (k, (t, icon, label)) in MORE.iter().enumerate() {
            let row = [rect[0] + pad, rect[1] + pad + k as f32 * ih, rect[2] - pad, rect[1] + pad + (k + 1) as f32 * ih];
            ui.button_as(id("more").child(k), row, Some(*icon), label, "board_item", Flags { selected: sk.tool == *t, disabled: false });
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

    /// 这一帧点了什么。小纸里的事交给 ink_pop。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, sk: &Sketcher) -> Option<Intent> {
        events.iter().find_map(|e| {
            if let Event::Clicked(i) = *e {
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
                let act = [("text", Act::NewText), ("sticky", Act::Sticky), ("frame", Act::Frame), ("image", Act::Image), ("undo", Act::Undo)];
                if let Some((_, it)) = act.into_iter().find(|(n, _)| i == id(n)) {
                    self.more = false;
                    return Some(Intent::Board(it));
                }
            }
            self.open.and_then(|t| self.pop.handle(e, theme, t, sk)).map(Intent::Pen)
        })
    }
}
