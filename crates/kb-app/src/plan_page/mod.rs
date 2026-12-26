//! 日程页（导航的"日程"，design/views.md「目标层级」、restyle-v3.md 第 5 节主人定的摆法）：上面两栏长期目标 | 中期目标，
//! 下面四象限、本周（待安排 + 周历）或本月（本月日历 + 记录热力）；盖住白板露出来的那块（聊天面板留着）。页面是 `plan` 模板建的一张系统页（assets/pages/plan.toml），
//! 画块、摆放、拖卡、落点都走 `UserPages::fixed("plan")`（user_page/，版面固定、拖的是卡不是块）。
//! 这里只剩日程自己的三件事：
//! - 顶行右边三档开关（四象限 / 本周 / 本月）：切到哪档就藏掉另外两档的块（`UserPages::hide`，按画法与跨度认）。
//! - 点亮一串：块按位置排成一串，前面的看板栏各是一级，其余（四象限、周历、待安排）合成最后一级；点第 i 级的一张目标卡，
//!   下一级只亮挂在它下面的（`Views::set_focus`），再往下的选择清掉；再点一次同一张取消。最后一级的卡点一下只是选中。
//! - 拖卡换父、落点由 `UserPages` 按组件报的落点认（kb-scene `components::parent_in` / `drop_in`）。
//! - 就地增删改（edit.rs）：顶行一颗＋，点开选单问加到哪一块（块名一列，`pop_menu`），选了就在那块标题下新写一项（属性只取这块查询的 `Feed::fresh`，不按点的位置写；四象限、周历的落点是拖卡时才认）；
//!   双击卡 = 打开它（和白板一样）；右键菜单「改名」改它的标题，还有打开 / 删除；四象限和待安排的圈点一下写 done。点空白只取消选中、收起手上的编辑。
//!   Esc、回车、点到外面都是存（空字不存）。写都经命令线程（create / patch / delete / set_property），快照回来画面才变。

use kb_domain::{view::{Show, Span, View}, Component, Id, Snapshot};
use kb_scene::draw::Rect;
use kb_ui::{Event, Flags, Icon, Ui};
use serde_json::json;

use crate::{
    measure::Measure,
    ops::Request,
    overlays::{Effect, Overlay, PageIn},
    paint,
    pop_menu::{column, PopMenu, Row},
    user_page::{self, touch::Touch, UserPages},
};

mod edit;

use edit::{Ending, ItemEdit, Target};

/// 页面里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("plan_page").part(name)
}

/// 顶行右边三档。
const MODES: [&str; 3] = ["四象限", "本周", "本月"];

pub struct PlanPage {
    pub open: bool,
    pages: UserPages,
    /// 当前档位：0 = 四象限，1 = 本周，2 = 本月。
    mode: usize,
    /// 每个看板栏里点中的目标（下标 i 的选择点亮第 i + 1 级）。
    picked: Vec<Option<Id>>,
    /// 顶行开关的矩形。
    mode_at: Option<Rect>,
    /// 顶行＋的选单：加到哪一块（点了发块 id）；＋的屏幕矩形（截图按它指）。
    add_menu: PopMenu<Id, ()>,
    plus_at: Option<Rect>,
    /// 正在就地写的一项，和这一帧它那张纸的矩形（物理像素；egui 那一趟用）。
    edit: Option<ItemEdit>,
    edit_at: Option<Rect>,
    /// 单击选中的卡；双击同一张就打开它。
    selected: Option<Id>,
    last_click: Option<(Id, f64, [f32; 2])>,
    /// 上一次单击某块空白处的时间和坐标（用于识别双击就地新建）。
    last_blank: Option<(Id, f64, [f32; 2])>,
    /// 从白板经顶部导航胶囊拖入的节点 id 列表：按住时跟手画幽灵叠卡，松手落入目标卡或视图块。
    external_drag: Option<(Vec<Id>, crate::cross_drop::Source)>,
    measure: Measure,
    /// 交给白板页面的：点亮一串（`Views::set_focus`）、点了最后一级里的一张卡（沉浸打开）。
    out: Vec<Effect>,
}

impl Default for PlanPage {
    fn default() -> Self {
        Self { open: false, pages: UserPages::fixed("plan"), mode: 0, picked: Vec::new(), mode_at: None, add_menu: PopMenu::new("plan_add"), plus_at: None, edit: None, edit_at: None, selected: None, last_click: None, last_blank: None, external_drag: None, measure: Measure::default(), out: Vec::new() }
    }
}

fn view_of(c: &Component) -> Option<(Show, Option<Span>)> {
    serde_json::from_str::<View>(&c.data).ok().map(|v| (v.show, v.span))
}

fn show_of(c: &Component) -> Option<Show> {
    view_of(c).map(|(s, _)| s)
}

impl PlanPage {
    /// 导航的"日程"。
    pub fn show(&mut self) {
        self.open = true;
        self.pages.show_home();
    }

    /// 从白板拖动经过顶部「日程」胶囊时接管正在拖的一叠卡。
    pub fn carry_external(&mut self, nodes: Vec<Id>, from: crate::cross_drop::Source) {
        if !nodes.is_empty() {
            self.external_drag = Some((nodes, from));
        }
    }

    pub(crate) fn source(&self) -> Option<crate::cross_drop::Source> {
        use crate::cross_drop::Source;
        if self.external_drag.is_some() { Some(Source::Calendar) }
        else { self.pages.lifting_note().then_some(Source::Scheduled) }
    }

    pub(crate) fn cancel_transfer(&mut self) -> Option<crate::cross_drop::Source> {
        self.external_drag.take().map(|(_, from)| from)
    }

    pub(crate) fn cancel_drag(&mut self) -> bool {
        self.pages.cancel_drag()
    }


    /// 上一帧画出来的卡 node 的屏幕矩形（截图按它指）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn card(&self, node: Id) -> Option<Rect> {
        self.pages.card(node)
    }

    /// 上一帧顶行＋的屏幕矩形（截图按它指）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn plus_rect(&self) -> Option<Rect> {
        self.plus_at
    }

    /// 上一帧＋选单的纸（截图按它点行）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn add_menu_rect(&self) -> Option<Rect> {
        self.add_menu.rect()
    }

    /// 截图用（离屏没有 egui）：往手上写着的那一项里放字。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn type_in(&mut self, text: &str) {
        if let Some(e) = &mut self.edit {
            e.line.text = text.into();
        }
    }

    /// 截图用：回车。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn enter(&mut self, row: f32) {
        self.ended(Ending::Save { next: self.edit.as_ref().is_some_and(ItemEdit::is_new) }, row);
    }

    /// 截图用：手上有没有在写的。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }

    /// 上一帧顶行开关的屏幕矩形（截图按它指）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn mode_rect(&self) -> Option<Rect> {
        self.mode_at
    }

    /// 页面上的块，按位置排（先上后下、同行先左后右）：点亮一串按这个顺序。
    fn chain(snap: &Snapshot) -> Vec<&Component> {
        let Some(region) = snap.page_from("plan") else { return Vec::new() };
        let mut comps: Vec<&Component> = snap.components.values().filter(|c| c.region == region.id).collect();
        user_page::by_place(&mut comps);
        comps
    }

    /// 单击选中（目标栏同时点亮一串），双击打开这张卡（和白板上一样）；改名在右键菜单。
    fn click(&mut self, f: &PageIn, block: Id, node: Id) {
        let pos = f.input.pointer.unwrap_or([0.0, 0.0]);
        let slop = (crate::interact::DOUBLE_SLOP * f.dpr as f64) as f32;
        let is_double = self.last_click.is_some_and(|(id, t, p)| {
            id == node && f.now - t <= crate::interact::DOUBLE_CLICK.as_secs_f64() && (pos[0] - p[0]).hypot(pos[1] - p[1]) <= slop
        });
        self.selected = Some(node);
        self.last_blank = None;
        if is_double {
            self.last_click = None;
            self.out.push(Effect::Open(node, crate::page_doc::Origin::Note));
            return;
        }
        self.last_click = Some((node, f.now, pos));
        let chain = Self::chain(f.snap);
        let goals = chain.iter().filter(|c| show_of(c) == Some(Show::Board)).count();
        let Some(at) = chain.iter().position(|c| c.id == block) else { return };
        if at >= goals {
            return;
        }
        self.picked.resize(goals, None);
        let slot = &mut self.picked[at];
        *slot = if *slot == Some(node) { None } else { Some(node) };
        self.picked[at + 1..].fill(None);
        self.out.extend(chain.iter().enumerate().skip(1).map(|(j, c)| Effect::Light(c.id, self.picked[j.min(goals) - 1])));
    }


    /// 就地改这张卡的标题（先把手上还没写完的存了）。右键菜单「改名」走它，截图也直接调。
    pub(crate) fn rename(&mut self, snap: &Snapshot, node: Id) {
        let was = snap.nodes.get(&node).map(|n| n.title.clone()).unwrap_or_default();
        self.begin(ItemEdit::new(Target::Old { node, was }));
    }

    /// 开始写一项；手上还没写完的先照"点到别处"存了。
    fn begin(&mut self, next: ItemEdit) {
        if let Some(old) = self.edit.take() {
            self.out.extend(old.request().map(Effect::Send));
        }
        self.edit = Some(next);
    }

    /// 在 block 里新写一项（`screen_at` 为 None 时紧贴标题下，Some 时落在双击位置）；属性 = `fresh` 合并落点属性 `drop_props`。
    fn add_at(&mut self, f: &PageIn, block: Id, screen_at: Option<[f32; 2]>, drop_props: Vec<(String, String)>) {
        let Some(&(_, r)) = self.pages.blocks().iter().find(|(b, _)| *b == block) else { return };
        let Some((show, span)) = f.snap.components.get(&block).and_then(view_of) else { return };
        if show == Show::Heatmap {
            return;
        }
        let mut props = f.feeds.get(&block).map(|x| x.fresh.clone()).unwrap_or_default();
        user_page::merge_props(&mut props, drop_props);
        if show == Show::Calendar && span != Some(Span::Month) {
            user_page::ensure_week_time(&mut props, f.feeds.get(&block).map(|v| &**v));
        }
        let st = f.theme.component_style(kb_domain::view::KIND, show.key());
        let comp_w = f.snap.components.get(&block).and_then(|c| c.size).map_or(f.cfg.width as f32 / 2.0, |s| s[0] as f32).max(1.0);
        let k = (r[2] - r[0]) / comp_w;
        let pad = st.padding * k;
        let top_after_title = pad + st.title.line(k) + pad / 2.0;
        let y = screen_at.map_or(top_after_title, |pos| (pos[1] - r[1]).max(top_after_title));
        let item_w = f.theme.ui_style("plan_item", &[]).size[0] * f.dpr;
        let max_x = (r[2] - r[0] - item_w).max(pad);
        let x = screen_at.map_or(pad, |pos| (pos[0] - r[0]).clamp(pad, max_x));
        let at = [x, y];
        self.begin(ItemEdit::new(Target::New { block, at, props }));
    }

    /// 在 block 里新写一项，写在块标题下面。属性 = 这块的 `fresh`。
    fn add(&mut self, f: &PageIn, block: Id) {
        self.add_at(f, block, None, Vec::new());
    }

    /// 这一帧点按的去处：单击空白取消选中、收起编辑；双击空白在落点处就地新建一项。
    fn touched(&mut self, f: &PageIn, touch: Touch) {
        match touch {
            Touch::Card { block, node } => self.click(f, block, node),
            Touch::Blank { block, at, drop_props } => {
                self.selected = None;
                self.last_click = None;
                if let Some(old) = self.edit.take() {
                    self.out.extend(old.request().map(Effect::Send));
                }
                let slop = (crate::interact::DOUBLE_SLOP * f.dpr as f64) as f32;
                let is_double = self.last_blank.is_some_and(|(b, t, p)| {
                    b == block
                        && f.now - t <= crate::interact::DOUBLE_CLICK.as_secs_f64()
                        && (at[0] - p[0]).hypot(at[1] - p[1]) <= slop
                });
                if is_double {
                    self.last_blank = None;
                    self.add_at(f, block, Some(at), drop_props);
                } else {
                    self.last_blank = Some((block, f.now, at));
                }
            }
            Touch::Rename { node } => self.rename(f.snap, node),
            Touch::Delete { node } => {
                if self.selected == Some(node) {
                    self.selected = None;
                }
                self.out.push(Effect::Send(Request::act("delete", json!({ "nodes": [node] }))));
            }
        }
    }

    /// 那一项的纸放哪（物理像素）：已有的盖在卡上（至少这么宽），新的在块里的落点（夹进块）。
    fn paper(&self, f: &PageIn) -> Option<Rect> {
        let size = f.theme.ui_style("plan_item", &[]).size.map(|v| v * f.dpr);
        match &self.edit.as_ref()?.target {
            Target::Old { node, .. } => {
                let c = self.pages.card(*node)?;
                let (mid, h) = ((c[1] + c[3]) / 2.0, (c[3] - c[1]).max(size[1]));
                Some([c[0], mid - h / 2.0, c[0] + (c[2] - c[0]).max(size[0]), mid + h / 2.0])
            }
            Target::New { block, at, .. } => {
                let b = self.pages.blocks().iter().find(|(id, _)| id == block)?.1;
                let x = (b[0] + at[0]).clamp(b[0], (b[2] - size[0]).max(b[0]));
                let y = (b[1] + at[1]).clamp(b[1], (b[3] - size[1]).max(b[1]));
                Some([x, y, x + size[0], y + size[1]])
            }
        }
    }

    /// 写完了：存、接着写下一项、放弃、删掉。
    fn ended(&mut self, how: Ending, row: f32) {
        if matches!(how, Ending::Keep) {
            return;
        }
        let Some(mut e) = self.edit.take() else { return };
        match how {
            Ending::Save { next } => {
                self.out.extend(e.request().map(Effect::Send));
                if next {
                    e.next(row);
                    self.edit = Some(e);
                }
            }
            Ending::Cancel | Ending::Keep => {}
        }
    }
    /// 关窗口或收口编辑前，把正在行内写的项刷成请求。
    pub fn flush_edit(&mut self) -> Option<Request> {
        self.edit_at = None;
        self.edit.take().and_then(|e| e.request())
    }

    /// 外部拖入时在指针下画一叠浮动的卡片幽灵（顶层 POPUP）。
    fn draw_external_ghost(ui: &mut Ui, f: &PageIn, measure: &mut Measure, nodes: &[Id], q: [f32; 2]) {
        let Some(&first) = nodes.first() else { return };
        let look = paint::style(f.theme, &["plan_item"], None);
        let size = look.size.map(|v| v * f.dpr);
        let r = [q[0] - size[0] / 2.0, q[1] - size[1] / 2.0, q[0] + size[0] / 2.0, q[1] + size[1] / 2.0];
        let back = nodes.len().saturating_sub(1).min(2);
        let off = paint::style(f.theme, &["inbox_dot"], None).size[0] * f.dpr;
        let mut out = Vec::new();
        for step in (1..=back).rev() {
            let shift = off * step as f32;
            let sr = [r[0] + shift, r[1] + shift, r[2] + shift, r[3] + shift];
            paint::sheet(&mut out, sr, &look, f.dpr);
            paint::outline(&mut out, f.theme, sr, &look, f.dpr);
        }
        paint::sheet(&mut out, r, &look, f.dpr);
        paint::outline(&mut out, f.theme, r, &look, f.dpr);
        let title = f.snap.nodes.get(&first).map(|n| n.title.as_str()).filter(|s| !s.is_empty()).unwrap_or("无标题");
        let pad = look.padding * f.dpr;
        let tx = r[0] + pad;
        let tw = (r[2] - r[0] - 2.0 * pad).max(0.0);
        let ty = (r[1] + r[3] - look.title.line(f.dpr)) / 2.0;
        paint::text_line(&mut out, f.theme, measure, [tx, ty], tw, title, &look.title, f.dpr);
        ui.layer(kb_ui::Layer::POPUP, |ui| crate::cross_drop::ghost(ui, f, q, out));
    }
}

impl Overlay for PlanPage {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        if let Some(req) = self.flush_edit() {
            self.out.push(Effect::Send(req));
        }
        self.open = false;
        self.last_blank = None;
        self.external_drag = None;
        self.add_menu.close();
        self.pages.close();
    }

    fn blur(&mut self) {
        if let Some(req) = self.flush_edit() {
            self.out.push(Effect::Send(req));
        }
        self.add_menu.close();
        self.pages.blur();
    }

    /// 画一帧；返回还要不要接着画（拖着时每帧都画）。
    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        self.pages.hide = match self.mode {
            0 => vec![(Show::Todo, None), (Show::Calendar, None), (Show::Heatmap, None)],
            1 => vec![(Show::Matrix, None), (Show::Calendar, Some(Span::Month)), (Show::Heatmap, None)],
            _ => vec![(Show::Matrix, None), (Show::Todo, None), (Show::Calendar, Some(Span::Week))],
        };
        let (mode, mode_at, plus_at) = (self.mode, &mut self.mode_at, &mut self.plus_at);
        let busy = self.pages.frame_with(ui, f, |ui, head| {
            // 顶行右边三档（页名由 UserPages 画在左边）。
            let mid = (head[1] + head[3]) / 2.0;
            let s = f.theme.ui_style("plan_switch", &[]).size.map(|v| v * f.dpr);
            let at = [head[2] - s[0], mid - s[1] / 2.0, head[2], mid + s[1] / 2.0];
            ui.segmented(id("mode"), at, &MODES, mode);
            *mode_at = Some(at);
            // ＋在开关左边：点了问加到哪一块。
            let p = f.theme.ui_style("user_page_plus", &[]);
            let ps = p.size.map(|v| v * f.dpr);
            let px = at[0] - p.padding * f.dpr - ps[0];
            let plus = [px, mid - ps[1] / 2.0, px + ps[0], mid + ps[1] / 2.0];
            ui.icon_button_as(id("plus"), plus, Icon::Plus, "user_page_plus", Flags::default());
            ui.hover_tag(id("plus_tag"), plus, [(plus[0] + plus[2]) / 2.0, plus[3] + ui.size("toolbar_tag")[1]], "加一项", "toolbar_tag", &mut self.measure);
            *plus_at = Some(plus);
        });
        self.add_menu.frame(ui, f.theme, f.dpr, f.area);
        for t in self.pages.take_touch() {
            self.touched(f, t);
        }
        // 选中卡的细框（非编辑态、非拖动中）
        if self.edit.is_none()
            && !self.pages.dragging_card()
            && let Some(node) = self.selected
            && let Some(r) = self.pages.card(node)
        {
            let mut ring = Vec::new();
            let st = paint::style(f.theme, &["plan_item"], None);
            paint::outline(&mut ring, f.theme, r, &st, f.dpr);
            ui.prims(ring);
        }
        // 就地写的那一项：纸画在块上面（字由 egui 那一趟打在上面）。
        self.edit_at = self.paper(f);
        if let Some(r) = self.edit_at {
            let st = f.theme.ui_style("plan_item", &[]);
            let mut paper = Vec::new();
            let look = paint::style(f.theme, &["plan_item"], None);
            paint::sheet(&mut paper, r, &look, f.dpr);
            paint::outline(&mut paper, f.theme, r, &look, f.dpr);
            ui.prims(paper);
            if let Some(e) = &self.edit {
                let t = edit::text_rect(r, f.theme, f.dpr);
                let mut out = Vec::new();
                paint::text_line(&mut out, f.theme, &mut self.measure, [t[0], (t[1] + t[3] - st.title.line(f.dpr)) / 2.0], t[2] - t[0], &e.line.text, &st.title, f.dpr);
                ui.prims(out);
            }
        }
        if self.external_drag.is_some() {
            let ptr = f.pointer.or(f.input.pointer);
            if f.input.released {
                if let Some((nodes, _)) = self.external_drag.take()
                    && let Some(q) = ptr
                {
                    match self.pages.external_drop_at(f, q) {
                        Some(user_page::ExternalDrop::Parent(to)) => {
                            let nodes: Vec<Id> = nodes.into_iter().filter(|&n| n != to).collect();
                            if !nodes.is_empty() {
                                let commands = crate::board_steps::reparent(&nodes, to);
                                let to = crate::ops::Destination::At { commands, message: "已挂入目标" };
                                self.out.push(Effect::Send(Request::Deliver { nodes, to }));
                            }
                        }
                        Some(user_page::ExternalDrop::Props(props)) => {
                            let commands = crate::board_steps::set_props(&nodes, &props);
                            let to = crate::ops::Destination::At { commands, message: "已排入日程" };
                            self.out.push(Effect::Send(Request::Deliver { nodes, to }));
                        }
                        None => {
                            self.out.push(Effect::DropCards(crate::cross_drop::Source::Calendar, nodes, q));
                        }
                    }
                }
            } else if !f.input.down {
                self.external_drag = None;
            } else {
                ui.cursor_hold(kb_ui::Cursor::Grabbing);
                if let (Some((nodes, _)), Some(q)) = (self.external_drag.as_ref(), ptr) {
                    Self::draw_external_ghost(ui, f, &mut self.measure, nodes, q);
                }
            }
        }
        busy || self.external_drag.is_some()
    }

    /// 顶行的两档（块里的点按、拖卡在里面页面的 `frame_with` 里认；＋和菜单的点击转给它）。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        // 块上的＋、条目菜单的点击在 UserPages 里认。
        self.pages.handle(events, f);
        for e in events {
            match *e {
                Event::Picked(i, n) if i == id("mode") => self.mode = n.min(MODES.len() - 1),
                Event::Clicked(i) if i == id("plus") => {
                    let rows = self.pages.titled_blocks().into_iter().map(|(b, title)| Row { act: b, icon: None, label: title, selected: false }).collect();
                    let at = self.plus_at.unwrap_or_default();
                    self.add_menu.open([at[0], at[3], at[0], at[3]], column(rows), None, ());
                }
                _ => {}
            }
        }
        if let Some((block, ())) = self.add_menu.handle(events) {
            self.add(f, block);
        }
    }

    /// egui 那一趟：就地写的那一项的输入。
    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        let (Some(e), Some(r)) = (self.edit.as_mut(), self.edit_at) else { return };
        let how = edit::show(ctx, e, r, f.theme, f.dpr);
        self.ended(how, r[3] - r[1]);
    }

    /// Esc：优先取消外部拖拽 / 收起加项菜单 / 收口手上行内编辑，否则收起卡片右键菜单。
    fn back(&mut self) -> bool {
        if self.external_drag.take().is_some() {
            true
        } else if self.add_menu.close() {
            true
        } else if self.edit.is_some() {
            let req = self.flush_edit();
            self.out.extend(req.map(Effect::Send));
            true
        } else {
            self.pages.back()
        }
    }

    fn take(&mut self) -> Vec<Effect> {
        let mut out = self.pages.take();
        out.append(&mut self.out);
        out
    }

    fn undo(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{
        Component, Id, Region, Snapshot,
        view::{Feed, Feeds, Show, Source, View},
    };
    use kb_ui::{Input, UiState};

    use super::*;
    use crate::{
        ai::AiInfo,
        comps::Parsed,
        layers::{self, Pass},
        page::Nav,
        transfer::Phase,
    };

    #[test]
    fn single_blank_click_deselects_while_double_blank_click_starts_edit_with_merged_drop_props() {
        let theme = kb_theme::load(&[]).expect("内置主题");
        let settings = Arc::new(crate::vault::default_settings());
        let mut snap = Snapshot::default();
        let region_id = Id(1);
        let block_id = Id(2);
        snap.regions.insert(region_id, Region { id: region_id, name: "日程".into(), bounds: [0.0; 4], style: None, page: Some("plan".into()) });
        let view_json = serde_json::to_string(&View {
            title: "四象限".into(),
            source: Source::Cards,
            query: Default::default(),
            show: Show::Matrix,
            span: None,
            fields: Default::default(),
            columns: Vec::new(),
            limit: None,
            plain: false,
        })
        .unwrap();
        snap.components.insert(block_id, Component { id: block_id, region: region_id, parent: None, kind: kb_domain::view::KIND.into(), pos: [300.0, 220.0], size: Some([600.0, 400.0]), z: 0.0, data: view_json });
        let snap = Arc::new(snap);
        let mut feeds = Feeds::default();
        feeds.insert(block_id, Arc::new(Feed {
            fresh: vec![("horizon".into(), "short".into()), ("urgency".into(), "0.50".into())],
            ..Feed::default()
        }));
        let comps: Parsed = snap.components.values().filter_map(|c| Some((c.id, kb_scene::components::parse(&c.kind, &c.data)?))).collect();
        let ai = AiInfo::default();
        let import = Phase::Idle;
        let space = crate::vault::space(&settings);

        let mut page = PlanPage::default();
        page.show();
        let input = Input::default();
        let (mut ui_state, mut nav) = (UiState::default(), Nav::new());
        let make_in = |now: f64| PageIn {
            theme: &theme,
            snap: &snap,
            area: [0.0, 0.0, 1280.0, 800.0],
            win: [1280.0, 800.0],
            input: &input,
            pointer: None,
            dpr: 1.0,
            now,
            unix: 0,
            reduced: true,
            root: None,
            feeds: &feeds,
            feeds_rev: 0,
            comps: &comps,
            cfg: &settings.page,
            settings: &settings,
            space,
            today: "2026-12-15",
            ai: &ai,
            import: &import,
            floats: false,
        };
        let f0 = make_in(1.0);
        let pass = Pass { theme: &theme, input: &input, dpr: 1.0, now: 1.0, reduced: true, win: f0.win, search: None, zen: false, peek: false };
        let _ = layers::run(&pass, &mut ui_state, &mut nav, |ui| page.frame(ui, &f0));
        let block_rect = page.pages.blocks().iter().find(|(id, _)| *id == block_id).expect("块已渲染").1;
        let click_at = [block_rect[0] + 80.0, block_rect[1] + 180.0];

        // 单击空白：只清选中，不建新项。
        page.selected = Some(Id(99));
        page.touched(&f0, Touch::Blank {
            block: block_id,
            at: click_at,
            drop_props: vec![("urgency".into(), "0.85".into()), ("importance".into(), "0.90".into())],
        });
        assert_eq!(page.selected, None);
        assert!(page.edit.is_none());

        // 500ms 内同位置再点：进入就地新建，并合并覆盖 fresh 里的 urgency，同时保留 horizon 并新增 importance。
        let f1 = make_in(1.2);
        page.touched(&f1, Touch::Blank {
            block: block_id,
            at: click_at,
            drop_props: vec![("urgency".into(), "0.85".into()), ("importance".into(), "0.90".into())],
        });
        let edit = page.edit.as_ref().expect("双击空白应打开行内编辑");
        match &edit.target {
            Target::New { block, at, props } => {
                assert_eq!(*block, block_id);
                assert!(at[0] > 40.0, "横坐标应跟随点击位置而不是跳回最左：{at:?}");
                assert!(at[1] >= (click_at[1] - block_rect[1]));
                assert_eq!(props, &vec![
                    ("horizon".to_string(), "short".to_string()),
                    ("urgency".to_string(), "0.85".to_string()),
                    ("importance".to_string(), "0.90".to_string()),
                ]);
            }
            Target::Old { .. } => panic!("expected Target::New"),
        }
    }

    #[test]
    fn carry_external_drop_dispatches_set_props_reparent_and_navbar_fallback() {
        use kb_domain::{
            Node,
            node::Status,
            view::{Horizon, Level, Row},
        };

        let theme = kb_theme::load(&[]).expect("内置主题");
        let settings = Arc::new(crate::vault::default_settings());
        let mut snap = Snapshot::default();
        let region_id = Id(1);
        let board_block = Id(2);
        let matrix_block = Id(3);
        let goal_node = Id(10);
        let dragged_node = Id(11);
        snap.regions.insert(region_id, Region { id: region_id, name: "日程".into(), bounds: [0.0; 4], style: None, page: Some("plan".into()) });
        snap.nodes.insert(dragged_node, Node { id: dragged_node, kind: "note".into(), status: Status::Draft, title: "新卡片".into(), body: String::new(), aliases: Vec::new() });
        snap.nodes.insert(goal_node, Node { id: goal_node, kind: "note".into(), status: Status::Draft, title: "长期目标卡".into(), body: String::new(), aliases: Vec::new() });

        let board_json = serde_json::to_string(&View {
            title: "长期目标".into(),
            source: Source::Cards,
            query: Default::default(),
            show: Show::Board,
            span: None,
            fields: Default::default(),
            columns: Vec::new(),
            limit: None,
            plain: false,
        })
        .unwrap();
        let matrix_json = serde_json::to_string(&View {
            title: "四象限".into(),
            source: Source::Cards,
            query: Default::default(),
            show: Show::Matrix,
            span: None,
            fields: Default::default(),
            columns: Vec::new(),
            limit: None,
            plain: false,
        })
        .unwrap();
        snap.components.insert(board_block, Component { id: board_block, region: region_id, parent: None, kind: kb_domain::view::KIND.into(), pos: [300.0, 140.0], size: Some([600.0, 240.0]), z: 0.0, data: board_json });
        snap.components.insert(matrix_block, Component { id: matrix_block, region: region_id, parent: None, kind: kb_domain::view::KIND.into(), pos: [300.0, 480.0], size: Some([600.0, 400.0]), z: 0.0, data: matrix_json });
        let snap = Arc::new(snap);

        let mut feeds = Feeds::default();
        feeds.insert(board_block, Arc::new(Feed {
            rows: vec![Row {
                id: goal_node,
                title: "长期目标卡".into(),
                level: Some(Level { horizon: Horizon::Long, tint: None, done: 0, total: 0 }),
                ..Row::default()
            }],
            ..Feed::default()
        }));
        feeds.insert(matrix_block, Arc::new(Feed {
            fresh: vec![("importance".into(), "0.50".into()), ("urgency".into(), "0.50".into())],
            ..Feed::default()
        }));
        let comps: Parsed = snap.components.values().filter_map(|c| Some((c.id, kb_scene::components::parse(&c.kind, &c.data)?))).collect();
        let ai = AiInfo::default();
        let import = Phase::Idle;
        let space = crate::vault::space(&settings);

        let mut page = PlanPage::default();
        page.show();
        let (mut ui_state, mut nav) = (UiState::default(), Nav::new());
        let area = [0.0, 60.0, 1280.0, 800.0];
        let win = [1280.0, 800.0];
        let run_frame = |page: &mut PlanPage, ui_state: &mut UiState, nav: &mut Nav, input: &Input| {
            let f = PageIn {
                theme: &theme,
                snap: &snap,
                area,
                win,
                input,
                pointer: input.pointer,
                dpr: 1.0,
                now: 1.0,
                unix: 0,
                reduced: true,
                root: None,
                feeds: &feeds,
                feeds_rev: 0,
                comps: &comps,
                cfg: &settings.page,
                settings: &settings,
                space,
                today: "2026-12-15",
                ai: &ai,
                import: &import,
                floats: false,
            };
            let pass = Pass { theme: &theme, input, dpr: 1.0, now: 1.0, reduced: true, win, search: None, zen: false, peek: false };
            let _ = layers::run(&pass, ui_state, nav, |ui| page.frame(ui, &f));
        };

        // 先画一帧，算出各块与目标卡位置。
        run_frame(&mut page, &mut ui_state, &mut nav, &Input::default());
        let matrix_rect = page.pages.blocks().iter().find(|(id, _)| *id == matrix_block).expect("四象限已渲染").1;
        let goal_rect = page.pages.card(goal_node).expect("目标卡已渲染");

        // 1. 拖入并松在四象限里 -> 发 SetProps。
        let drop_matrix = [(matrix_rect[0] + matrix_rect[2]) / 2.0, (matrix_rect[1] + matrix_rect[3]) / 2.0];
        page.carry_external(vec![dragged_node], crate::cross_drop::Source::Board);
        run_frame(&mut page, &mut ui_state, &mut nav, &Input { down: true, pointer: Some(drop_matrix), ..Input::default() });
        assert!(page.external_drag.is_some());
        run_frame(&mut page, &mut ui_state, &mut nav, &Input { down: false, released: true, pointer: Some(drop_matrix), ..Input::default() });
        assert!(page.external_drag.is_none());
        let fx = page.take();
        assert!(fx.iter().any(|e| matches!(e, Effect::Send(Request::Deliver { nodes, to: crate::ops::Destination::At { commands, message: "已排入日程" } }) if nodes == &vec![dragged_node] && commands.iter().any(|c| c["args"]["key"] == "importance"))));
        assert!(!fx.iter().any(|e| matches!(e, Effect::Notice(_))), "写入前不能宣告成功");

        // 2. 拖入并松在长期目标卡上 -> 发 Reparent。
        let drop_goal = [(goal_rect[0] + goal_rect[2]) / 2.0, (goal_rect[1] + goal_rect[3]) / 2.0];
        page.carry_external(vec![dragged_node], crate::cross_drop::Source::Board);
        run_frame(&mut page, &mut ui_state, &mut nav, &Input { down: false, released: true, pointer: Some(drop_goal), ..Input::default() });
        let fx = page.take();
        assert!(fx.iter().any(|e| matches!(e, Effect::Send(Request::Deliver { nodes, to: crate::ops::Destination::At { commands, message: "已挂入目标" } }) if nodes == &vec![dragged_node] && commands[0]["args"]["to"] == goal_node.to_string())));

        // 3. 仍在顶部导航栏松手 -> 交给外层按导航胶囊分流，空白处取消；窗口失焦（!down && !released）仅取消拖拽。
        let drop_nav = [640.0, 20.0];
        page.carry_external(vec![dragged_node], crate::cross_drop::Source::Board);
        run_frame(&mut page, &mut ui_state, &mut nav, &Input { down: false, released: false, pointer: Some(drop_nav), ..Input::default() });
        assert!(page.external_drag.is_none());
        assert!(!page.take().iter().any(|e| matches!(e, Effect::DropCards(..))), "失焦未松手不得误落库");

        page.carry_external(vec![dragged_node], crate::cross_drop::Source::Board);
        run_frame(&mut page, &mut ui_state, &mut nav, &Input { down: false, released: true, pointer: Some(drop_nav), ..Input::default() });
        assert!(page.take().iter().any(|e| matches!(e, Effect::DropCards(crate::cross_drop::Source::Calendar, nodes, at) if nodes == &vec![dragged_node] && *at == drop_nav)));

        // 4. 周历新建（无时刻纯日期）自动补上默认时刻 T09:00，且 Esc 优先取消外部拖拽。
        let week_block = Id(4);
        let mut snap2 = (*snap).clone();
        let week_json = serde_json::to_string(&View {
            title: "本周".into(),
            source: Source::Cards,
            query: Default::default(),
            show: Show::Calendar,
            span: Some(Span::Week),
            fields: Default::default(),
            columns: Vec::new(),
            limit: None,
            plain: false,
        })
        .unwrap();
        snap2.components.insert(week_block, Component { id: week_block, region: region_id, parent: None, kind: kb_domain::view::KIND.into(), pos: [300.0, 500.0], size: Some([600.0, 400.0]), z: 0.0, data: week_json });
        let snap2 = Arc::new(snap2);
        let mut feeds2 = feeds.clone();
        feeds2.insert(week_block, Arc::new(Feed { fresh: vec![("due".into(), "2026-12-15".into())], ..Feed::default() }));
        let comps2: Parsed = snap2.components.values().filter_map(|c| Some((c.id, kb_scene::components::parse(&c.kind, &c.data)?))).collect();
        page.mode = 1;
        let f_week = PageIn {
            theme: &theme,
            snap: &snap2,
            area,
            win,
            input: &Input::default(),
            pointer: None,
            dpr: 1.0,
            now: 2.0,
            unix: 0,
            reduced: true,
            root: None,
            feeds: &feeds2,
            feeds_rev: 0,
            comps: &comps2,
            cfg: &settings.page,
            settings: &settings,
            space,
            today: "2026-12-15",
            ai: &ai,
            import: &import,
            floats: false,
        };
        let pass = Pass { theme: &theme, input: &Input::default(), dpr: 1.0, now: 2.0, reduced: true, win, search: None, zen: false, peek: false };
        let _ = layers::run(&pass, &mut ui_state, &mut nav, |ui| page.frame(ui, &f_week));
        page.add(&f_week, week_block);
        let Some(ItemEdit { target: Target::New { props, .. }, .. }) = &page.edit else { panic!("应打开本周新建") };
        assert!(props.iter().any(|(k, v)| k == "due" && v == "2026-12-15T09:00"), "本周纯日期应补上默认时刻：{props:?}");
        page.carry_external(vec![dragged_node], crate::cross_drop::Source::Board);
        assert!(page.back(), "Esc 应先取消外部拖拽");
        assert!(page.external_drag.is_none());
    }
}
