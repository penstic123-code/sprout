//! 两级浮条（kb-ui 画，ui-redesign.md「白板编辑规矩」浮条、预览）：选中物上方的一排图标钮，钮上画着当前值。
//! 卡：卡面（样式在前、颜色在后，末尾自选色）· 边框 · 标题 · 字号 · ⋯；区域：风格（可改色样式下方动态带颜色行，黑板带三档深色，固定材质不带颜色行）· 封面 · ⋯；混选：颜色 · ⋯。点一颗原地换成这一类的选项（左边返回箭头；每个选项是一枚真缩样加底下的短名字，标题装饰是压在"标题"二字上的真装饰；卡面与风格面板摆法在 panel.rs），选了不收；
//! 指着选项先预览（`preview()` 交给白板画，不写库），移开还原；点了才发 `Out::Edit`（一次命令、一次撤销）。顶上放不下放下面。
//! 钮和选项是哪些、写什么：options.rs；选区读什么：select.rs；角上圆钮（聚焦看"展开"）：enter.rs；"⋯"的操作清单和执行：board_act.rs；框的"⋯"多一项"留白"，点开原地列几档（选项在主题 `[float_bar] pads`，写进实例的 `pad`，没有悬停预览：留白改的是框的几何，要重排整块白板）。
//! 只摆控件、把点了什么变成改法（`Out`）；写库是 ops.rs 的 Restyle。占的地方登记进命中表（`layers::LINES`），白板不会同时收到这一下。

pub mod enter;
pub mod options;
mod panel;
pub mod select;

use std::collections::HashSet;

use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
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

/// 每组选项的胶囊画什么：卡面、边框、装饰画一张缩小的卡，标题装饰用 H（装饰压在上面），字号用 Aa，区域样式只画材质底样不叠加文字。
fn sample_of<'a>(g: Group, o: &Opt, theme: &'a Theme) -> Sample<'a> {
    let s = &theme.float_bar.sample;
    match g {
        Group::Face => Sample::Face,
        Group::Border => Sample::Border,
        Group::Decor => Sample::Decor(o.decor),
        Group::Heading => Sample::Text(&s.heading),
        Group::Style => Sample::Text(""),
        _ => Sample::Text(&s.text),
    }
}

/// 这一帧浮条要的：主题、白板（选区的屏幕位置）、快照、选中的实例、dpr、聊天栏占的宽、窗口、指针（悬停预览）、时钟与减少动效开关。
pub struct In<'a> {
    pub theme: &'a Theme,
    pub board: &'a Board,
    pub snap: &'a Snapshot,
    pub selected: &'a HashSet<Id>,
    pub d: f32,
    pub side: f32,
    pub win: [f32; 2],
    pub pointer: Option<[f32; 2]>,
    pub now: f64,
    pub reduced: bool,
}

/// 点了什么。
pub enum Out {
    Edit(PatchEdit),
    Act(Act),
    /// 封面二级菜单点击「选图片」：由白板页打开本地选图框。
    PickCover,
    /// 传送门切换贴纸样式（拱门 / 汽车 / 火车 / 飞机）。
    PortalLook(String),
    /// 传送门清除封面图。
    PortalClearCover,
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
    /// 悬停预览或刚点击等待落盘期间锚定选中矩形，避免预览改尺寸把浮条顶离鼠标造成来回闪烁。
    stable_rect: Option<Rect>,
    /// 浮条外框尺寸 / 位置与初现淡入的平滑过渡（切换一二级、换选区时不硬跳）。
    bar_rect: Motion<[f32; 4]>,
    appear: Motion<f32>,
    /// 缓存当前展开组的选项缩样（按主题版本、选区代次、展开组失效），避免鼠标每移动 1px 重算整组 `Theme::look`。
    cached_opts: Option<((u64, u64, Option<Group>), Vec<Opt>)>,
    /// 缓存一级各组按钮的当前缩样（按主题版本、选区代次失效）。
    cached_current: Option<((u64, u64), Vec<(Group, Option<Opt>)>)>,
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
    /// 留白回"⋯"，标题笔色回"标题"，自选色调色板回"卡面"或"风格"，别的回一级。
    pub fn back(&mut self) -> bool {
        let was = self.level;
        self.level = match was {
            Some(Group::Pad) => Some(Group::More),
            Some(Group::HeadingColor) => Some(Group::Heading),
            Some(Group::Color) if self.sel.mode == Mode::Frames => Some(Group::Style),
            Some(Group::Color) if self.sel.mode == Mode::Cards => Some(Group::Face),
            _ => None,
        };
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
        let name = self.sel.tint.clone().flatten().filter(|n| theme.family(n).is_some()).unwrap_or_else(|| theme.global.sticky.clone());
        let c = theme.family(&name).and_then(|f| f.get("solid")).unwrap_or_default().0;
        rgb_hsv([c[0], c[1], c[2]])
    }

    /// 摆控件，并按指着的选项更新预览。selected 传空集就是这一帧不出（拖动、编辑、聚焦时）；返回是否还有过渡动画在走。
    pub fn frame(&mut self, ui: &mut Ui, a: &In) -> bool {
        self.shown = false;
        self.edits.clear();
        self.pal_at = 0;
        self.acts.clear();
        self.bar_rect.reduced = a.reduced;
        self.appear.reduced = a.reduced;
        let hovered = if a.selected.is_empty() {
            self.level = None;
            self.held = None;
            self.stable_rect = None;
            self.bar_rect = Motion::default();
            self.appear = Motion::default();
            None
        } else {
            self.layout(ui, a)
        };
        self.sync_preview(a, hovered);
        self.bar_rect.sweep() | self.appear.sweep()
    }

    fn layout(&mut self, ui: &mut Ui, a: &In) -> Option<PatchEdit> {
        let (theme, d) = (a.theme, a.d);
        if self.sel.refresh(a.snap, theme, a.board, a.selected) {
            self.level = None;
            self.held = None;
            self.stable_rect = None;
        }
        let raw_rect = a.board.index().bounds(&self.sel.targets)?;
        let sel_rect = if self.previewed.is_some() || self.held.is_some() {
            self.stable_rect.unwrap_or(raw_rect)
        } else {
            self.stable_rect = Some(raw_rect);
            raw_rect
        };
        let st = theme.ui_style("float_bar", &[]);
        // size[0]：顶上留多少（不贴导航）；size[1]：离选中物多远。
        let (pad, reserve, gap) = (st.padding * d, st.size[0] * d, st.size[1] * d);
        let (btn, cap, item) = (ui.size("float_btn"), ui.size("float_cap"), ui.size("float_item"));
        let groups = options::groups(self.sel.mode);
        // 选项格：胶囊在上、短名字在下，大小取主题 [float_bar] cell。
        let cell = theme.float_bar.cell.map(|v| v * d);
        // 展开后的内容：选项（或操作、调色板）每个多大、几个、整块多高；按（主题版本、选区代次、当前组）缓存。
        let opt_key = (theme.version, self.sel.serial, self.level);
        if self.cached_opts.as_ref().is_none_or(|(k, _)| *k != opt_key) {
            let built = self.level.map(|g| options::options(g, theme, &self.sel)).unwrap_or_default();
            self.cached_opts = Some((opt_key, built));
        }
        let opts_len = self.cached_opts.as_ref().map_or(0, |(_, v)| v.len());
        let more = if self.level == Some(Group::More) { board_act::more(&self.sel) } else { Vec::new() };
        // 框多一项"留白"（点开几档）；右键菜单没有。
        let pads = self.sel.mode == Mode::Frames;
        let more_n = more.len() + usize::from(pads);
        let hl_mode = self.level == Some(Group::HeadingColor);
        // 子白板「风格」展开时按当前选中的框皮肤决定下面要不要带颜色行（以及带七色板还是黑板三档深色）。
        let style_frame = (self.level == Some(Group::Style))
            .then(|| {
                let active = match self.held.as_ref() {
                    Some((PatchEdit::Frame(f), _)) => Some(f.clone()),
                    _ => self.sel.frame.clone(),
                };
                active.map(|f| {
                    let p = kb_theme::NodePatch { frame: f, ..Default::default() };
                    theme.frame_for(Some(&p))
                })
            })
            .flatten();
        let style_color = style_frame.as_ref().map_or(kb_theme::FrameColor::Fixed, kb_theme::Frame::color_mode);
        let cells = if hl_mode {
            self.hl_cells(theme)
        } else if self.level == Some(Group::Style) && style_color == kb_theme::FrameColor::Shades {
            style_frame
                .as_ref()
                .map(|f| f.shades.iter().map(|s| (s.color.0, PatchEdit::Tint(Some(s.name.clone())))).collect())
                .unwrap_or_default()
        } else {
            self.cells(theme)
        };
        let cols = cells.len().max(1);
        let colors: Vec<[f32; 4]> = cells.iter().map(|(c, _)| *c).collect();
        let selected = if self.level == Some(Group::Style) && style_color == kb_theme::FrameColor::Shades {
            let cur = match self.held.as_ref() {
                Some((PatchEdit::Tint(t), _)) => t.as_deref(),
                _ => self.sel.tint.as_ref().and_then(Option::as_deref),
            };
            cur.and_then(|t| cells.iter().position(|(_, e)| matches!(e, PatchEdit::Tint(Some(n)) if n == t))).or((!cells.is_empty()).then_some(0))
        } else {
            cells.iter().position(|(_, e)| self.is_current(e))
        };
        let pal = Palette { cells: &colors, cols, recent: &[], selected, custom: Some(self.hsv) };
        // 卡面 / 风格面板里的颜色行：同一份格子排成一行，不带自选色方块（末尾的自选色入口打开颜色组那块完整的调色板）。
        let pal_row = Palette { custom: None, ..pal };
        let sep = pad * 2.0;
        let run = |n: usize, w: f32| w * n as f32 + pad * n.saturating_sub(1) as f32;
        let grid = match self.level {
            Some(Group::Face) => {
                let cur_face = match self.held.as_ref() {
                    Some((PatchEdit::Face(f), _)) => f.as_deref(),
                    _ => self.sel.face.as_ref().and_then(Option::as_deref),
                };
                let tintable = !matches!(cur_face, Some("kraft" | "dark"));
                let (pal_sz, hue_sz) = if tintable { (Some(ui.palette_size(&pal_row)), Some(cap)) } else { (None, None) };
                Some(panel::face_panel(opts_len, theme.float_bar.face_cols as usize, cell, pal_sz, hue_sz, pad, sep))
            }
            Some(Group::Style) => {
                let (pal_sz, hue_sz) = match style_color {
                    kb_theme::FrameColor::Palette => (Some(ui.palette_size(&pal_row)), Some(cap)),
                    kb_theme::FrameColor::Shades if !cells.is_empty() => (Some(ui.palette_size(&pal_row)), None),
                    _ => (None, None),
                };
                Some(panel::style_panel(opts_len, cell, pal_sz, hue_sz, pad, sep))
            }
            _ => None,
        };
        let (body_w, body_h) = match self.level {
            None => (run(groups.len(), btn[0]), btn[1]),
            Some(Group::Color | Group::HeadingColor) => {
                let s = ui.palette_size(&pal);
                (btn[0] + pad + s[0], s[1].max(btn[1]))
            }
            Some(Group::More) => (btn[0] + pad + run(more_n, item[0]), item[1].max(btn[1])),
            Some(Group::Pad) => (btn[0] + pad + run(theme.float_bar.pads.len(), item[0]), item[1].max(btn[1])),
            Some(Group::PortalLook) => (btn[0] + pad + run(kb_domain::portal::LOOKS.len(), item[0]), item[1].max(btn[1])),
            Some(Group::Cover) if self.sel.mode == Mode::Portal => (btn[0] + pad + run(2, item[0]), item[1].max(btn[1])),
            Some(Group::Cover) => (btn[0] + pad + run(4, item[0]), item[1].max(btn[1])),
            // 卡面 / 子白板风格面板：上面是选项格，下面按需展开一行颜色；位置全在 panel.rs。
            Some(Group::Face | Group::Style) => {
                let p = grid.as_ref().expect("面板已算");
                (btn[0] + pad + p.size[0], p.size[1].max(btn[1]))
            }
            Some(_) => (btn[0] + pad + run(opts_len, cell[0]), cell[1].max(btn[1])),
        };
        let (w, h) = (body_w + pad * 2.0, body_h + pad * 2.0);
        // 选中物上方居中，顶上放不下（不到 reserve）就放下面；左右夹在白板露出来的部分里。
        let x0 = ((sel_rect[0] + sel_rect[2] - w) / 2.0).clamp(a.side + pad, (a.win[0] - w - pad).max(a.side + pad));
        let y0 = if sel_rect[1] - gap - h >= reserve { sel_rect[1] - gap - h } else { (sel_rect[3] + gap).min(a.win[1] - h - pad) };
        let bar: Rect = [x0, y0, x0 + w, y0 + h];
        let anim_bar = self.bar_rect.drive(0, bar, theme.transition("hover"), a.now);
        let alpha = self.appear.drive_from(0, 0.0, 1.0, theme.transition("panel"), a.now);
        let fading = alpha < 1.0;
        let morphing = anim_bar != bar;
        if fading {
            ui.prims([Prim::Layer { clip: [0.0, 0.0, a.win[0], a.win[1]], alpha, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] }]);
        }
        ui.surface(id("bg"), anim_bar, "float_bar");
        if morphing {
            ui.prims([Prim::Clip { rect: anim_bar, radius: st.radius * d, corner: st.corner }]);
        }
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
                // 面板带下面一行颜色（高过一颗钮）时返回箭头靠上，别飘在中间。
                let back = if grid.as_ref().is_some_and(|p| p.pal.is_some()) { [left, top, left + btn[0], top + btn[1]] } else { at(left, btn) };
                ui.icon_button_as(id("back"), back, Icon::ChevronLeft, "float_btn", Flags::default());
                let x = left + btn[0] + pad;
                match g {
                    Group::Color | Group::HeadingColor => {
                        let origin = [x, top];
                        ui.palette(id("pal"), origin, &pal);
                        ui.icon(ui.palette_cell_rect(origin, cols, 0), Icon::Follow, "float_btn");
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
                    Group::PortalLook => {
                        for (k, &look) in kb_domain::portal::LOOKS.iter().enumerate() {
                            let r = at(x + k as f32 * (item[0] + pad), item);
                            ui.button_as(id("portal_look").part(look), r, None, kb_domain::portal::look_label(look), "float_item", on(self.sel.portal_look.as_deref() == Some(look)));
                        }
                    }
                    Group::Cover if self.sel.mode == Mode::Portal => {
                        let has_cover = self.sel.portal_cover.as_ref().is_some_and(Option::is_some);
                        let step = item[0] + pad;
                        ui.button_as(id("cover_pick"), at(x, item), Some(Icon::Image), "选图片", "float_item", on(has_cover));
                        ui.button_as(id("portal_cover_clear"), at(x + step, item), Some(Icon::Close), "清除", "float_item", on(!has_cover));
                    }
                    Group::Cover => {
                        let cur = self.sel.cover.as_ref();
                        let is_auto = cur.is_some_and(|v| v.is_none());
                        let is_mark = cur.is_some_and(|v| v.as_deref() == Some("mark"));
                        let is_line = cur.is_some_and(|v| v.as_deref() == Some("line"));
                        let is_custom = cur.is_some_and(|v| v.as_deref().is_some_and(|s| !matches!(s, "mark" | "line" | "text")));
                        let step = item[0] + pad;
                        ui.button_as(id("cover_pick"), at(x, item), Some(Icon::Image), "选图片", "float_item", on(is_custom));
                        let choices = [
                            (Icon::Board, "板内图", is_auto, PatchEdit::Cover(None)),
                            (Icon::Marker, "荧光笔", is_mark, PatchEdit::Cover(Some("mark".into()))),
                            (Icon::Text, "下划线", is_line, PatchEdit::Cover(Some("line".into()))),
                        ];
                        for (k, (icon, label, active, edit)) in choices.into_iter().enumerate() {
                            let r = at(x + (k + 1) as f32 * step, item);
                            ui.button_as(id("opt").part(&k.to_string()), r, Some(icon), label, "float_item", on(active));
                            if over(r) && !active {
                                hovered = Some(edit.clone());
                            }
                            self.edits.push(edit);
                        }
                    }
                    Group::Face | Group::Style => {
                        let p = grid.as_ref().expect("面板已算");
                        let shift = |r: Rect| [r[0] + x, r[1] + top, r[2] + x, r[3] + top];
                        if let Some((_, opts)) = self.cached_opts.as_ref() {
                            for (k, o) in opts.iter().enumerate() {
                                let r = shift(p.faces[k]);
                                ui.captioned_capsule(id("opt").part(&k.to_string()), r, &o.name, sample_of(g, o, theme), &o.look, o.scale, on(o.on));
                                if over(r) {
                                    hovered = Some(o.edit.clone());
                                }
                            }
                            self.edits = opts.iter().map(|o| o.edit.clone()).collect();
                        }
                        if let Some(pal_pos) = p.pal {
                            let origin = [x + pal_pos[0], top + pal_pos[1]];
                            ui.palette(id("pal"), origin, &pal_row);
                            let show_clear = g == Group::Face || style_color == kb_theme::FrameColor::Palette;
                            if show_clear {
                                ui.icon(ui.palette_cell_rect(origin, cols, 0), Icon::Follow, "float_btn");
                            }
                            for (k, (_, e)) in cells.iter().enumerate() {
                                if over(ui.palette_cell_rect(origin, cols, k)) {
                                    hovered = Some(e.clone());
                                }
                            }
                            if let Some(hue_rect) = p.hue {
                                ui.hue_button(id("custom"), shift(hue_rect), "float_cap", Flags::default());
                            }
                            self.pal_at = self.edits.len();
                            self.edits.extend(cells.into_iter().map(|(_, e)| e));
                        }
                    }
                    _ => {
                        // 标题装饰的"标题"二字在选项格里放大一点，装饰才看得清（一级钮窄，不放大）。
                        let zoom = if g == Group::Heading { theme.float_bar.heading_scale } else { 1.0 };
                        if let Some((_, opts)) = self.cached_opts.as_ref() {
                            for (k, o) in opts.iter().enumerate() {
                                let r = at(x + k as f32 * (cell[0] + pad), cell);
                                ui.captioned_capsule(id("opt").part(&k.to_string()), r, &o.name, sample_of(g, o, theme), &o.look, o.scale * zoom, on(o.on));
                                if over(r) {
                                    hovered = Some(o.edit.clone());
                                }
                            }
                            self.edits = opts.iter().map(|o| o.edit.clone()).collect();
                        }
                    }
                }
            }
        }
        if morphing {
            ui.prims([Prim::Unclip]);
        }
        if fading {
            ui.prims([Prim::Unlayer]);
        }
        ui.claim(anim_bar);
        self.shown = true;
        hovered
    }

    /// 颜色那一格一格：第一格"无色 / 恢复默认"（`Tint(None)`，卡片与白板均支持悬停预览清空与恢复默认色），再是主题 `[float_bar] colors` 的区域色。
    fn cells(&self, theme: &Theme) -> Vec<([f32; 4], PatchEdit)> {
        let clear = std::iter::once((Rgba::default().0, PatchEdit::Tint(None)));
        let colors = theme.float_bar.colors.iter().map(|n| (theme.family(n).and_then(|f| f.get("solid")).unwrap_or_default().0, PatchEdit::Tint(Some(n.clone()))));
        clear.chain(colors).collect()
    }

    /// 标题荧光笔 / 装饰的色格：第一格"跟卡走"（清掉 hl_tint），再是主题色板。
    fn hl_cells(&self, theme: &Theme) -> Vec<([f32; 4], PatchEdit)> {
        let follow = Some((Rgba::default().0, PatchEdit::HlTint(None)));
        let colors = theme.float_bar.colors.iter().map(|n| (theme.family(n).and_then(|f| f.get("solid")).unwrap_or_default().0, PatchEdit::HlTint(Some(n.clone()))));
        follow.into_iter().chain(colors).collect()
    }

    /// 选项 e 是不是选区现在的颜色（选中的几张不一样就都不是）。
    fn is_current(&self, e: &PatchEdit) -> bool {
        match e {
            PatchEdit::Tint(t) => self.sel.tint.as_ref() == Some(t),
            PatchEdit::HlTint(t) => self.sel.hl_tint.as_ref() == Some(t),
            _ => false,
        }
    }

    /// 一级的一颗钮：底下一行短名字（`Group::label`）；上面卡面 / 边框 / 装饰 / 封面画图标（当前值的小样太淡认不出是什么钮），
    /// 其余组画当前值的小图（每组画法不同）；"⋯"只画图标。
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
                let rad = theme.ui_style("float_dot", &[]).radius * d;
                let mut prims = vec![Prim::Fill { rect: tray, radius: rad, corner: 1.0, color: look.fill.0 }];
                // 托盘没有边线（"无"样式）时用悬停胶囊那条细线勾出轮廓，免得浅色托盘融进浮条底。
                let line = if look.stroke.width > 0.0 { look.stroke.clone() } else { theme.ui_style("float_cap_hover", &[]).stroke };
                kb_scene::pencil::ring(&mut prims, tray, rad, 1.0, line.color.0, line.width * d);
                ui.stroke_button(fid, r, "float_btn", prims, flags);
                ui.caption(r, g.label());
            }
            Group::More => ui.icon_button_as(fid, r, Icon::More, "float_btn", flags),
            Group::Face | Group::Border | Group::Decor | Group::Cover | Group::PortalLook => {
                let icon = match g {
                    Group::Face => Icon::FaceSheet,
                    Group::Border => Icon::PicFrame,
                    Group::Decor => Icon::Ribbon,
                    Group::PortalLook => Icon::Portal,
                    // 封面的图标跟着当前封面走。
                    _ => match self.sel.cover.as_ref().and_then(|v| v.as_deref()) {
                        Some("mark") => Icon::Marker,
                        Some("line" | "text") => Icon::Text,
                        _ => Icon::Image,
                    },
                };
                ui.button_as(fid, r, None, "", "float_btn", flags);
                let art = ui.caption_rect(r);
                ui.icon(art, icon, "float_btn");
                ui.caption(r, g.label());
            }
            _ => {
                let key = (theme.version, self.sel.serial);
                if self.cached_current.as_ref().is_none_or(|(k, _)| *k != key) {
                    let built = options::groups(self.sel.mode)
                        .iter()
                        .copied()
                        // 只算画小样的那几组。
                        .filter(|x| matches!(x, Group::Heading | Group::Size | Group::Style))
                        .map(|x| (x, options::current(x, theme, &self.sel)))
                        .collect();
                    self.cached_current = Some((key, built));
                }
                if let Some((_, list)) = self.cached_current.as_ref()
                    && let Some((_, Some(o))) = list.iter().find(|(x, _)| *x == g)
                {
                    ui.captioned_capsule(fid, r, g.label(), sample_of(g, o, theme), &o.look, o.scale, flags);
                }
            }
        }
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
                    } else if i == id("cover_pick") {
                        out.push(Out::PickCover);
                    } else if i == id("portal_cover_clear") {
                        out.push(Out::PortalClearCover);
                    } else if let Some(&look) = kb_domain::portal::LOOKS.iter().find(|&&l| i == id("portal_look").part(l)) {
                        out.push(Out::PortalLook(look.into()));
                    } else if let Some(k) = (0..self.edits.len()).find(|k| i == id("opt").part(&k.to_string())) {
                        // 在标题装饰栏再次点击当前全部选中项共享的"荧光笔"（或下划线 / 页签）：展开二级调色板选颜色；混合选区（self.sel.heading == None）首次点击应先统一套用该标题装饰。
                        let picked = self.edits[k].clone();
                        if self.level == Some(Group::Heading)
                            && let PatchEdit::Heading(Some(ref name)) = picked
                            && name != "none"
                            && self.sel.heading.as_ref().is_some_and(|h| h.as_deref().unwrap_or("mark") == name.as_str())
                        {
                            self.level = Some(Group::HeadingColor);
                            let color_name = self.sel.hl_tint.clone().flatten().or_else(|| self.sel.tint.clone().flatten()).unwrap_or_else(|| theme.global.sticky.clone());
                            let c = theme.family(&color_name).and_then(|f| f.get("solid")).unwrap_or_default().0;
                            self.hsv = rgb_hsv([c[0], c[1], c[2]]);
                        } else if !matches!(&picked, PatchEdit::Cover(c) if self.sel.cover.as_ref() == Some(c)) {
                            edit = Some(picked);
                        }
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
                    let hex = rgb_hex(hsv_rgb(self.hsv));
                    let e = if self.level == Some(Group::HeadingColor) { PatchEdit::HlTint(Some(hex)) } else { PatchEdit::Tint(Some(hex)) };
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
