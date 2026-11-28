//! 两级浮条（kb-ui 画，ui-redesign.md「白板编辑规矩」浮条、预览）：选中物上方的一排图标钮，钮上画着当前值。
//! 卡：卡面（样式在前、颜色在后，末尾自选色）· 边框 · 标题 · 字号 · ⋯；区域：颜色 · 样式 · 封面 · ⋯；混选：颜色 · ⋯。点一颗原地换成这一类的选项（左边返回箭头；每个选项是一枚真缩样加底下的短名字，标题装饰是压在"标题"二字上的真装饰；卡面选项多，按主题列数换行成面板，下面一行颜色，摆法在 panel.rs），选了不收；
//! 指着选项先预览（`preview()` 交给白板画，不写库），移开还原；点了才发 `Out::Edit`（一次命令、一次撤销）。顶上放不下放下面。
//! 钮和选项是哪些、写什么：options.rs；选区读什么：select.rs；选中文件夹 / 区域的"进入"钮：enter.rs；"⋯"的操作清单和执行：board_act.rs；框的"⋯"多一项"留白"，点开原地列几档（选项在主题 `[float_bar] pads`，写进实例的 `pad`，没有悬停预览：留白改的是框的几何，要重排整块白板）。
//! 只摆控件、把点了什么变成改法（`Out`）；写库是 ops.rs 的 Restyle。占的地方登记进命中表（`layers::LINES`），白板不会同时收到这一下。

pub mod enter;
pub mod options;
mod panel;
pub mod select;

use std::collections::HashSet;

use kb_domain::{Id, Snapshot};
use kb_scene::{
    Board,
    draw::{Prim, Rect},
    ui::Preview,
};
use kb_theme::{PatchEdit, Rgba, Theme};
use kb_ui::{Event, Flags, Icon, Palette, Sample, Ui, hsv_rgb, id::Id as UiId, rgb_hex, rgb_hsv};

use crate::board_act::{self, Act};
use options::{Group, Opt};
use select::{Mode, Sel};

fn id(part: &str) -> UiId {
    UiId::new("float_bar").part(part)
}

/// 每组选项的胶囊画什么：卡面、边框画一张缩小的卡，标题装饰用 H（装饰压在上面），字号用 Aa，区域样式只画材质底样不叠加文字。
fn sample_of<'a>(g: Group, theme: &'a Theme) -> Sample<'a> {
    let s = &theme.float_bar.sample;
    match g {
        Group::Face => Sample::Face,
        Group::Border => Sample::Border,
        Group::Heading => Sample::Text(&s.heading),
        Group::Style => Sample::Text(""),
        _ => Sample::Text(&s.text),
    }
}

/// 这一帧浮条要的：主题、白板（选区的屏幕位置）、快照、选中的实例、dpr、聊天栏占的宽、窗口、指针（悬停预览）。
pub struct In<'a> {
    pub theme: &'a Theme,
    pub board: &'a Board,
    pub snap: &'a Snapshot,
    pub selected: &'a HashSet<Id>,
    pub d: f32,
    pub side: f32,
    pub win: [f32; 2],
    pub pointer: Option<[f32; 2]>,
}

/// 点了什么。
pub enum Out {
    Edit(PatchEdit),
    Act(Act),
}

#[derive(Default)]
pub struct FloatBar {
    sel: Sel,
    /// 展开着哪一颗（None = 一级）。
    level: Option<Group>,
    /// 自选色此刻的 HSV。
    hsv: [f32; 3],
    /// 这一帧摆出的选项 / 操作（点中第 k 个就是第 k 个）。
    edits: Vec<PatchEdit>,
    /// 调色板的第 k 格对应 edits 的第 pal_at + k 个（卡面一排里颜色排在样式后面）。
    pal_at: usize,
    acts: Vec<Act>,
    shown: bool,
    /// 正拖着自选色：拖动中只预览，松手才写。
    sliding: Option<PatchEdit>,
    /// 刚点的那一下：写库的快照回来（版本变了）之前接着预览它，免得松开指针到新快照到之间闪回旧样子。
    held: Option<(PatchEdit, u64)>,
    previewed: Option<PatchEdit>,
    preview: Preview,
}

impl FloatBar {
    /// 要改的实例（选中的那些）和单选时的那一个。
    pub fn targets(&self) -> Vec<Id> {
        let mut v: Vec<Id> = self.sel.targets.iter().copied().collect();
        v.sort();
        v
    }

    pub fn single(&self) -> Option<Id> {
        self.sel.single
    }

    /// 要改的实例的集合（命令 Restyle 用）。
    pub fn target_set(&self) -> &HashSet<Id> {
        &self.sel.targets
    }

    /// 白板这一帧该按这份预览画（None = 没在预览）。
    pub fn preview(&self) -> Option<&Preview> {
        self.previewed.is_some().then_some(&self.preview)
    }

    /// Esc：展开着就回上一屏，返回有没有回。
    /// 留白那一屏回到"⋯"，别的回一级。
    pub fn back(&mut self) -> bool {
        let was = self.level;
        self.level = (was == Some(Group::Pad)).then_some(Group::More);
        was.is_some()
    }

    /// 截图用：直接展开某一颗。
    pub fn expand(&mut self, g: Group, theme: &Theme) {
        self.level = Some(g);
        self.hsv = self.current_hsv(theme);
    }

    /// 截图用：假装指着这个选项（预览）。
    pub fn point_at(&mut self, e: PatchEdit) {
        self.sliding = Some(e);
    }

    fn current_hsv(&self, theme: &Theme) -> [f32; 3] {
        let name = self.sel.tint.clone().flatten().unwrap_or_else(|| theme.global.sticky.clone());
        let c = theme.family(&name).and_then(|f| f.get("solid")).unwrap_or_default().0;
        rgb_hsv([c[0], c[1], c[2]])
    }

    /// 摆控件，并按指着的选项更新预览。selected 传空集就是这一帧不出（拖动、编辑、聚焦时）。
    pub fn frame(&mut self, ui: &mut Ui, a: &In) {
        self.shown = false;
        self.edits.clear();
        self.pal_at = 0;
        self.acts.clear();
        let hovered = if a.selected.is_empty() {
            self.level = None;
            self.held = None;
            None
        } else {
            self.layout(ui, a)
        };
        self.sync_preview(a, hovered);
    }

    fn layout(&mut self, ui: &mut Ui, a: &In) -> Option<PatchEdit> {
        let (theme, d) = (a.theme, a.d);
        if self.sel.refresh(a.snap, theme, a.board, a.selected) {
            self.level = None;
            self.held = None;
        }
        let sel_rect = a.board.index().bounds(&self.sel.targets)?;
        if self.sel.mode == Mode::Frames && self.sel.single.is_some() {
            enter::button(ui, theme, id("enter"), sel_rect, kb_ui::Icon::Enter, d);
        }
        let st = theme.ui_style("float_bar", &[]);
        // size[0]：顶上留多少（不贴导航）；size[1]：离选中物多远。
        let (pad, reserve, gap) = (st.padding * d, st.size[0] * d, st.size[1] * d);
        let (btn, cap, item) = (ui.size("float_btn"), ui.size("float_cap"), ui.size("float_item"));
        let groups = options::groups(self.sel.mode);
        // 选项格：胶囊在上、短名字在下，大小取主题 [float_bar] cell。
        let cell = theme.float_bar.cell.map(|v| v * d);
        // 展开后的内容：选项（或操作、调色板）每个多大、几个、整块多高。
        let opts: Vec<Opt> = self.level.map(|g| options::options(g, theme, &self.sel)).unwrap_or_default();
        let more = if self.level == Some(Group::More) { board_act::more(&self.sel) } else { Vec::new() };
        // 框多一项"留白"（点开几档）；右键菜单没有。
        let pads = self.sel.mode == Mode::Frames;
        let more_n = more.len() + usize::from(pads);
        let cells = self.cells(theme);
        let cols = cells.len().max(1);
        let colors: Vec<[f32; 4]> = cells.iter().map(|(c, _)| *c).collect();
        let selected = cells.iter().position(|(_, e)| self.is_current(e));
        let pal = Palette { cells: &colors, cols, recent: &[], selected, custom: Some(self.hsv) };
        // 卡面一排的颜色：同一份格子排成一行，不带自选色方块（末尾的自选色入口打开颜色组那块完整的调色板）。
        let pal_row = Palette { custom: None, ..pal };
        let sep = pad * 2.0;
        let run = |n: usize, w: f32| w * n as f32 + pad * n.saturating_sub(1) as f32;
        let face = (self.level == Some(Group::Face)).then(|| {
            let hue = cap;
            panel::face_panel(opts.len(), theme.float_bar.face_cols as usize, cell, ui.palette_size(&pal_row), hue, pad, sep)
        });
        let (body_w, body_h) = match self.level {
            None => (run(groups.len(), btn[0]), btn[1]),
            Some(Group::Color) => {
                let s = ui.palette_size(&pal);
                (btn[0] + pad + s[0], s[1].max(btn[1]))
            }
            Some(Group::More) => (btn[0] + pad + run(more_n, item[0]), item[1].max(btn[1])),
            Some(Group::Pad) => (btn[0] + pad + run(theme.float_bar.pads.len(), item[0]), item[1].max(btn[1])),
            Some(Group::Cover) => (btn[0] + pad + run(opts.len(), btn[0]), btn[1]),
            // 卡面面板：上面卡面格换行排，下面一行颜色（跟框走 · 色格 · 自选色入口）；位置全在 panel.rs。
            Some(Group::Face) => {
                let p = face.as_ref().expect("卡面层有面板");
                (btn[0] + pad + p.size[0], p.size[1].max(btn[1]))
            }
            Some(_) => (btn[0] + pad + run(opts.len(), cell[0]), cell[1].max(btn[1])),
        };
        let (w, h) = (body_w + pad * 2.0, body_h + pad * 2.0);
        // 选中物上方居中，顶上放不下（不到 reserve）就放下面；左右夹在白板露出来的部分里。
        let x0 = ((sel_rect[0] + sel_rect[2] - w) / 2.0).clamp(a.side + pad, (a.win[0] - w - pad).max(a.side + pad));
        let y0 = if sel_rect[1] - gap - h >= reserve { sel_rect[1] - gap - h } else { (sel_rect[3] + gap).min(a.win[1] - h - pad) };
        let bar: Rect = [x0, y0, x0 + w, y0 + h];
        ui.surface(id("bg"), bar, "float_bar");
        let (left, top) = (bar[0] + pad, bar[1] + pad);
        let at = |x: f32, size: [f32; 2]| -> Rect {
            let y = top + (body_h - size[1]) / 2.0;
            [x, y, x + size[0], y + size[1]]
        };
        let mut hovered = None;
        let over = |r: Rect| a.pointer.is_some_and(|p| p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3]);
        let on = |selected: bool| Flags { selected, disabled: false };
        match self.level {
            None => {
                for (k, &g) in groups.iter().enumerate() {
                    let r = at(left + k as f32 * (btn[0] + pad), btn);
                    self.group_button(ui, theme, g, r, d);
                }
            }
            Some(g) => {
                // 面板高过一颗钮时返回箭头靠上，别飘在中间。
                let back = if face.is_some() { [left, top, left + btn[0], top + btn[1]] } else { at(left, btn) };
                ui.icon_button_as(id("back"), back, Icon::ChevronLeft, "float_btn", Flags::default());
                let x = left + btn[0] + pad;
                match g {
                    Group::Color => {
                        let origin = [x, top];
                        ui.palette(id("pal"), origin, &pal);
                        if self.sel.mode == Mode::Cards {
                            ui.icon(ui.palette_cell_rect(origin, cols, 0), Icon::Follow, "float_btn");
                        }
                        for (k, (_, e)) in cells.iter().enumerate() {
                            if over(ui.palette_cell_rect(origin, cols, k)) {
                                hovered = Some(e.clone());
                            }
                        }
                        self.edits = cells.into_iter().map(|(_, e)| e).collect();
                    }
                    Group::More => {
                        for (k, it) in more.iter().enumerate() {
                            let r = at(x + k as f32 * (item[0] + pad), item);
                            ui.button_as(id("act").part(&k.to_string()), r, Some(it.icon), it.label, "float_item", on(false));
                            self.acts.push(it.act);
                        }
                        if pads {
                            let r = at(x + more.len() as f32 * (item[0] + pad), item);
                            ui.button_as(id("pad"), r, Some(Icon::Frame), "留白", "float_item", on(false));
                        }
                    }
                    Group::Pad => {
                        for (k, step) in theme.float_bar.pads.iter().enumerate() {
                            let r = at(x + k as f32 * (item[0] + pad), item);
                            ui.button_as(id("act").part(&k.to_string()), r, None, &step.label, "float_item", on(self.sel.pad == Some(step.tier())));
                            self.acts.push(Act::Pad(step.tier()));
                        }
                    }
                    Group::Cover => {
                        for (k, o) in opts.iter().enumerate() {
                            let r = at(x + k as f32 * (btn[0] + pad), btn);
                            let name = if let PatchEdit::Glyph(n) = &o.edit { n.as_deref() } else { None };
                            self.glyph_button(ui, theme, id("opt").part(&k.to_string()), r, r, name, on(o.on));
                            if over(r) {
                                hovered = Some(o.edit.clone());
                            }
                        }
                        self.edits = opts.into_iter().map(|o| o.edit).collect();
                    }
                    Group::Face => {
                        let p = face.as_ref().expect("卡面层有面板");
                        let shift = |r: Rect| [r[0] + x, r[1] + top, r[2] + x, r[3] + top];
                        for (k, o) in opts.iter().enumerate() {
                            let r = shift(p.faces[k]);
                            ui.captioned_capsule(id("opt").part(&k.to_string()), r, &o.name, sample_of(g, theme), &o.look, o.scale, on(o.on));
                            if over(r) {
                                hovered = Some(o.edit.clone());
                            }
                        }
                        self.edits = opts.into_iter().map(|o| o.edit).collect();
                        let origin = [x + p.pal[0], top + p.pal[1]];
                        ui.palette(id("pal"), origin, &pal_row);
                        if self.sel.mode == Mode::Cards {
                            ui.icon(ui.palette_cell_rect(origin, cols, 0), Icon::Follow, "float_btn");
                        }
                        for (k, (_, e)) in cells.iter().enumerate() {
                            if over(ui.palette_cell_rect(origin, cols, k)) {
                                hovered = Some(e.clone());
                            }
                        }
                        ui.hue_button(id("custom"), shift(p.hue), "float_cap", Flags::default());
                        self.pal_at = self.edits.len();
                        self.edits.extend(cells.into_iter().map(|(_, e)| e));
                    }
                    _ => {
                        // 标题装饰的"标题"二字在选项格里放大一点，装饰才看得清（一级钮窄，不放大）。
                        let zoom = if g == Group::Heading { theme.float_bar.heading_scale } else { 1.0 };
                        for (k, o) in opts.iter().enumerate() {
                            let r = at(x + k as f32 * (cell[0] + pad), cell);
                            ui.captioned_capsule(id("opt").part(&k.to_string()), r, &o.name, sample_of(g, theme), &o.look, o.scale * zoom, on(o.on));
                            if over(r) {
                                hovered = Some(o.edit.clone());
                            }
                        }
                        self.edits = opts.into_iter().map(|o| o.edit).collect();
                    }
                }
            }
        }
        ui.claim(bar);
        self.shown = true;
        hovered
    }

    /// 颜色那一格一格：卡多第一格"跟框走"（不写色），再是主题 `[float_bar] colors` 的区域色。
    fn cells(&self, theme: &Theme) -> Vec<([f32; 4], PatchEdit)> {
        let follow = (self.sel.mode == Mode::Cards).then(|| (Rgba::default().0, PatchEdit::Tint(None)));
        let colors = theme.float_bar.colors.iter().map(|n| (theme.family(n).and_then(|f| f.get("solid")).unwrap_or_default().0, PatchEdit::Tint(Some(n.clone()))));
        follow.into_iter().chain(colors).collect()
    }

    /// 选项 e 是不是选区现在的颜色（选中的几张不一样就都不是）。
    fn is_current(&self, e: &PatchEdit) -> bool {
        matches!(e, PatchEdit::Tint(t) if self.sel.tint.as_ref() == Some(t))
    }

    /// 一级的一颗钮：上面是当前值的小图（每组画法不同），底下一行短名字（`Group::label`）；"⋯"只画图标。
    fn group_button(&mut self, ui: &mut Ui, theme: &Theme, g: Group, r: Rect, d: f32) {
        let fid = id(g.name());
        let flags = Flags::default();
        match g {
            Group::Color => {
                // 区域 / 混选的颜色钮：一块区域托盘（底和边线按当前区域色），一眼是"给区域上色"；没写色画默认托盘。
                let tint = self.sel.tint.clone().flatten();
                let look = options::frame_look(theme, tint.as_deref(), None);
                let mini = ui.caption_rect(r);
                let [cx, cy] = [(mini[0] + mini[2]) / 2.0, (mini[1] + mini[3]) / 2.0];
                let [w, h] = ui.size("float_dot").map(|v| v / 2.0);
                let tray = [cx - w, cy - h, cx + w, cy + h];
                let rad = h / 3.0;
                let mut prims = vec![Prim::Fill { rect: tray, radius: rad, corner: 1.0, color: look.fill.0 }];
                // 托盘没有边线（"无"样式）时用悬停胶囊那条细线勾出轮廓，免得浅色托盘融进浮条底。
                let line = if look.stroke.width > 0.0 { look.stroke.clone() } else { theme.ui_style("float_cap_hover", &[]).stroke };
                kb_scene::pencil::ring(&mut prims, tray, rad, 1.0, line.color.0, line.width * d);
                ui.stroke_button(fid, r, "float_btn", prims, flags);
                ui.caption(r, g.label());
            }
            Group::More => ui.icon_button_as(fid, r, Icon::More, "float_btn", flags),
            Group::Cover => {
                let name = self.sel.glyph.clone().flatten();
                let art = ui.caption_rect(r);
                self.glyph_button(ui, theme, fid, r, art, name.as_deref(), flags);
                ui.caption(r, g.label());
            }
            _ => {
                if let Some(o) = options::current(g, theme, &self.sel) {
                    ui.captioned_capsule(fid, r, g.label(), sample_of(g, theme), &o.look, o.scale, flags);
                }
            }
        }
    }

    /// 封面的线图钮：线图用画在卡上同一个画法（kb-scene doodle）；没挑（None）画一个淡淡的空图框。
    #[allow(clippy::too_many_arguments)]
    fn glyph_button(&self, ui: &mut Ui, theme: &Theme, bid: UiId, r: Rect, art: Rect, name: Option<&str>, flags: Flags) {
        let [size, line] = ui.size("float_glyph");
        let at = [(art[0] + art[2] - size) / 2.0, (art[1] + art[3] - size) / 2.0];
        let ink = theme.ui_style("float_btn", &[]).title.color.0;
        let mut prims = Vec::new();
        match name.and_then(|n| theme.doodle.get(n)) {
            Some(g) => kb_scene::doodle::paint(&mut prims, g, at, size, &kb_scene::doodle::Ink { ink, paper: [0.0; 4], tint: None, width: line }),
            None => kb_scene::pencil::ring(&mut prims, [at[0], at[1], at[0] + size, at[1] + size], size / 6.0, 1.0, [ink[0], ink[1], ink[2], ink[3] * 0.5], line),
        }
        ui.stroke_button(bid, r, "float_btn", prims, flags);
    }

    /// 指着的（或拖着自选色的、刚点的）选项 → 预览。变了才重做；预览只写在这里的内存里，不碰库。
    fn sync_preview(&mut self, a: &In, hovered: Option<PatchEdit>) {
        let held = self.held.as_ref().filter(|(_, rev)| *rev == a.snap.rev).map(|(e, _)| e.clone());
        let want = hovered.or_else(|| self.sliding.clone()).or(held);
        if want == self.previewed {
            return;
        }
        if let Some(e) = &want {
            self.preview.serial += 1;
            self.preview.patches = self
                .sel
                .styles
                .iter()
                .filter_map(|(id, text)| {
                    let new = e.apply(text.as_deref()).ok()?;
                    Some((*id, new.and_then(|t| a.theme.parse_patch(&t).ok()).unwrap_or_default()))
                })
                .collect();
        }
        self.previewed = want;
    }

    /// 这一帧点了什么。rev：此刻的快照版本（点中的那一下接着预览到它变）。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, rev: u64) -> Vec<Out> {
        if !self.shown {
            return Vec::new();
        }
        let mut out = Vec::new();
        for ev in events {
            let mut edit = None;
            match *ev {
                Event::Clicked(i) => {
                    if let Some(&g) = options::groups(self.sel.mode).iter().find(|g| i == id(g.name())) {
                        self.level = Some(g);
                        self.hsv = self.current_hsv(theme);
                    } else if i == id("back") {
                        self.back();
                    } else if i == id("custom") {
                        // 卡面的自由色就是颜色组的自选色：同一块调色板、写同一个 Tint。
                        self.level = Some(Group::Color);
                        self.hsv = self.current_hsv(theme);
                    } else if i == id("pad") {
                        self.level = Some(Group::Pad);
                    } else if i == id("enter") {
                        out.push(Out::Act(Act::Enter));
                    } else if let Some(k) = (0..self.edits.len()).find(|k| i == id("opt").part(&k.to_string())) {
                        edit = Some(self.edits[k].clone());
                    } else if let Some(k) = (0..self.acts.len()).find(|k| i == id("act").part(&k.to_string())) {
                        out.push(Out::Act(self.acts[k]));
                    }
                }
                Event::Picked(i, k) if i == id("pal") => edit = self.edits.get(self.pal_at + k).cloned(),
                Event::Slid(i, v, released) if i == id("pal").part("sv") || i == id("pal").part("hue") => {
                    if i == id("pal").part("sv") {
                        (self.hsv[1], self.hsv[2]) = (v[0], 1.0 - v[1]);
                    } else {
                        self.hsv[0] = v[0];
                    }
                    let e = PatchEdit::Tint(Some(rgb_hex(hsv_rgb(self.hsv))));
                    if released {
                        self.sliding = None;
                        edit = Some(e);
                    } else {
                        self.sliding = Some(e);
                    }
                }
                _ => {}
            }
            if let Some(e) = edit {
                self.held = Some((e.clone(), rev));
                out.push(Out::Edit(e));
            }
        }
        out
    }
}
