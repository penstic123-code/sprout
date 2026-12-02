//! 日程页（导航的"日程"，design/views.md「目标层级」、restyle-v3.md 第 5 节主人定的摆法）：上面两栏长期目标 | 中期目标，
//! 下面四象限或周历；盖住白板露出来的那块（同主页，聊天面板留着）。页面是 `plan` 模板建的一张系统页（assets/pages/plan.toml），
//! 画块、摆放、拖卡、落点都走 `UserPages::fixed("plan")`（user_page/，同主页那一个循环，只是版面固定、拖的是卡不是块）。
//! 这里只剩日程自己的三件事：
//! - 顶行右边两档开关（四象限 / 本周）：切到哪档就藏掉另一档的块（`UserPages::hide`，按画法认）。
//! - 点亮一串：块按位置排成一串，前面的看板栏各是一级，其余（四象限、周历、待安排）合成最后一级；点第 i 级的一张目标卡，
//!   下一级只亮挂在它下面的（`Views::set_focus`），再往下的选择清掉；再点一次同一张取消。最后一级的卡点一下只是选中。
//! - 拖卡换父、落点由 `UserPages` 按组件报的落点认（kb-scene `components::parent_in` / `drop_in`）。
//! - 就地增删改（edit.rs）：顶行一颗＋，点开选单问加到哪一块（块名一列，`pop_menu`），选了就在那块标题下新写一项（属性取这块查询的 `Feed::fresh`，再压上点的位置的落点：四象限按位置写重要 / 紧急、周历按格子写日期时刻）；
//!   双击卡 = 打开它（和白板一样）；右键菜单「改名」改它的标题，还有打开 / 删除；四象限和待安排的圈点一下写 done。点空白只取消选中、收起手上的编辑。
//!   Esc、回车、点到外面都是存（空字不存）。写都经命令线程（create / patch / delete / set_property），快照回来画面才变。

use kb_domain::{view::{Show, View}, Component, Id, Snapshot};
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

/// 顶行右边两档。
const MODES: [&str; 2] = ["四象限", "本周"];

pub struct PlanPage {
    pub open: bool,
    pages: UserPages,
    /// 本周档。
    week: bool,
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
    measure: Measure,
    /// 交给白板页面的：点亮一串（`Views::set_focus`）、点了最后一级里的一张卡（沉浸打开）。
    out: Vec<Effect>,
}

impl Default for PlanPage {
    fn default() -> Self {
        Self { open: false, pages: UserPages::fixed("plan"), week: false, picked: Vec::new(), mode_at: None, add_menu: PopMenu::new("plan_add"), plus_at: None, edit: None, edit_at: None, selected: None, last_click: None, measure: Measure::default(), out: Vec::new() }
    }
}

fn show_of(c: &Component) -> Option<Show> {
    serde_json::from_str::<View>(&c.data).ok().map(|v| v.show)
}

impl PlanPage {
    /// 导航的"日程"。
    pub fn show(&mut self) {
        self.open = true;
        self.pages.show_home();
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
        if is_double {
            self.last_click = None;
            self.out.push(Effect::Open(node, crate::page_view::Origin::Note));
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

    /// 在 block 里新写一项，写在块标题下面。属性 = 这块的 `fresh`。新建只走顶行＋，点空白不新建（`touched`）。
    fn add(&mut self, f: &PageIn, block: Id) {
        let Some(&(_, r)) = self.pages.blocks().iter().find(|(b, _)| *b == block) else { return };
        let Some(show) = f.snap.components.get(&block).and_then(show_of) else { return };
        let props = f.feeds.get(&block).map(|x| x.fresh.clone()).unwrap_or_default();
        let st = f.theme.component_style(kb_domain::view::KIND, show.key());
        let comp_w = f.snap.components.get(&block).and_then(|c| c.size).map_or(f.cfg.width as f32 / 2.0, |s| s[0] as f32).max(1.0);
        let k = (r[2] - r[0]) / comp_w;
        let pad = st.padding * k;
        let at = [pad, pad + st.title.line(k) + pad / 2.0];
        self.begin(ItemEdit::new(Target::New { block, at, props }));
    }

    /// 这一帧点按的去处。点空白只取消选中、收起编辑，不再不停冒出新卡；新建只走 ＋ 钮。
    fn touched(&mut self, f: &PageIn, touch: Touch) {
        match touch {
            Touch::Card { block, node } => self.click(f, block, node),
            Touch::Blank { .. } => {
                self.selected = None;
                self.last_click = None;
                if let Some(old) = self.edit.take() {
                    self.out.extend(old.request().map(Effect::Send));
                }
            }
            Touch::Rename { node } => self.rename(f.snap, node),
            Touch::Delete { node } => {
                if self.selected == Some(node) {
                    self.selected = None;
                }
                self.out.push(Effect::Send(Request::Act("delete", json!({ "nodes": [node] }))));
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
        self.pages.hide = if self.week { vec![Show::Matrix] } else { vec![Show::Calendar, Show::Todo] };
        let (week, mode_at, plus_at) = (self.week, &mut self.mode_at, &mut self.plus_at);
        let busy = self.pages.frame_with(ui, f, |ui, head| {
            // 顶行右边两档（页名由 UserPages 画在左边）。
            let mid = (head[1] + head[3]) / 2.0;
            let s = f.theme.ui_style("plan_switch", &[]).size.map(|v| v * f.dpr);
            let at = [head[2] - s[0], mid - s[1] / 2.0, head[2], mid + s[1] / 2.0];
            ui.segmented(id("mode"), at, &MODES, usize::from(week));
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
        busy
    }

    /// 顶行的两档（块里的点按、拖卡在里面页面的 `frame_with` 里认；＋和菜单的点击转给它）。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        // 块上的＋、条目菜单的点击在 UserPages 里认。
        self.pages.handle(events, f);
        for e in events {
            match *e {
                Event::Picked(i, n) if i == id("mode") => self.week = n == 1,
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

    /// Esc：优先收口手上行内编辑（存，空字不存，同点到外面），否则收起卡片右键菜单。
    fn back(&mut self) -> bool {
        if self.add_menu.close() {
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
