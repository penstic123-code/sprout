//! 闪卡页（restyle-v3.md P12b，ui-redesign.md「闪卡规矩」）：盖住白板露出来的那块（聊天面板留着）。
//! 首页：顶行「今日复习 N」（跨包连着复习）+ ＋；左栏卡包文件夹（右下角写这一包还有几张要学），右栏锁定预览当前包（微歪斜卡片，点卡直接打开编辑、点标题进卡包，悬停切换但不窜回）；
//! 单击文件夹 = 进卡包，右键文件夹 = 重命名 / 换封面 / 换颜色（一行色点）/ 移到… / 删除卡包，把一个文件夹拖到另一个上 = 放进去；
//! 右上 ＋ 建卡包（先起名）或新建闪卡（进「未分类」并打开编辑）。卡包按建包先后排。
//! 卡包里：顶行「⋯」（卡包操作、筛选、排序）、「＋」（新建闪卡、从笔记选卡、新建子卡包）、「开始复习」（本包到期 + 新卡）；
//! 卡包层数不限：有子卡包就在下面出一排（右键同文件夹），返回每次回上一层；
//! 网格里的卡片可左键打开编辑、右键编辑、「移到…」或取消闪卡。
//!
//! 这个文件放页的状态、对外的几个入口和 Overlay 的接线；首页在 home.rs，拖在 drag.rs，菜单在 menus.rs，右栏换包过渡在 transition.rs，
//! 卡包页的网格在 grid.rs，复习页在 study*.rs。

mod data;
mod dialogs;
mod drag;
mod floats;
mod folder;
mod grid;
mod home;
mod menus;
mod mover;
mod mover_tiles;
mod place;
mod study;
mod study_card;
mod study_data;
mod study_end;
mod study_place;
mod study_related;
mod suggest;
mod transition;

use std::{collections::{HashMap, HashSet}, path::PathBuf};

use kb_domain::Id;
use kb_motion::Motion;
use kb_scene::draw::Rect;
use kb_ui::{Event, Icon, Ui};
use serde_json::{Value, json};

pub use data::{Card, Deck, DeckKey, DeckList, SourceGroup, Within};
use data::{At, WITHINS};
pub use dialogs::Picker;
use dialogs::{Prompt, PromptKind};
use drag::{DragCard, DragDeck, DragSource};
use grid::{Filter, SORTS};
use home::Asked;
use menus::{CtxAct, PlusAct};
use mover::Mover;
pub use mover::Moving;
pub use study::{Reveal, Study};
#[cfg(feature = "shots")] // 只有截图要的再导出
pub use study::Grade;
#[cfg(feature = "shots")] // 只有截图要的再导出
pub use study_data::{Ask, Face, Kind, rich};

use crate::{
    image_pick::Pick,
    measure::Measure,
    ops::{next_tag, Request},
    overlays::{Effect, Overlay, PageIn},
    page_doc::Origin,
    pop_menu::PopMenu,
};
/// 闪卡页里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("recall").part(name)
}

pub(super) fn source_icon(kind: &str) -> Icon {
    match kind {
        "book" => Icon::Book,
        "board" => Icon::Board,
        "chat" => Icon::Chat,
        _ => Icon::Cards,
    }
}

struct Marquee {
    start: [f32; 2],
    now: [f32; 2],
    base: HashSet<Id>,
    moved: bool,
}

impl Marquee {
    fn rect(&self) -> Rect {
        [self.start[0].min(self.now[0]), self.start[1].min(self.now[1]), self.start[0].max(self.now[0]), self.start[1].max(self.now[1])]
    }
}

/// 首页 n 个文件夹各在哪（截图按它把指针放到某一包上）。
#[cfg(feature = "shots")] // 只有截图用
pub fn folder_rects(theme: &kb_theme::Theme, area: Rect, dpr: f32, n: usize) -> Vec<Rect> {
    place::places(theme, area, dpr, n, &[]).folders
}

#[derive(Default)]
pub struct Recall {
    /// 开着（导航点了"闪卡"）。
    pub open: bool,
    pub decks: DeckList,
    /// 每包、每种排序的卡（`deck_cards` 的回答）；快照换了版本全部作废。
    pub cards: HashMap<At, Vec<Card>>,
    /// 未分类里的自动来源叠（`deck_cards` 的 `sources`）。
    pub sources: HashMap<At, Vec<SourceGroup>>,
    /// 本帧首页右栏画出的来源叠。
    home_sources: Vec<SourceGroup>,
    /// 当前选中的自动来源筛选（`SourceGroup::key`）。
    selected_source: Option<String>,
    /// 上次点击首页来源胶囊的（key，时刻），用于双击进入过滤后的未分类。
    last_source_click: Option<(String, f64)>,
    /// 进了哪一包（None = 首页）。
    pub inside: Option<DeckKey>,
    pub filter: Filter,
    /// `SORTS` 的第几档。
    pub sort: usize,
    /// 右侧当前预览的卡包：None 表示默认展示「未分类」闪卡；悬停左侧卡包时切到对应卡包。
    preview: DeckKey,
    /// 鼠标离开左侧文件夹的时刻，用于短暂防抖后平滑切回「未分类」。
    leave_at: Option<f64>,
    /// 未分类闪卡的时间筛选（全部 / 今天 / 近7天 / 近30天）。
    time_range: Within,
    /// 右栏换包 / 换时间档的过渡。
    switch: transition::Switch,
    /// 从右侧预览区或卡包网格拖向卡包 / 子卡包的卡片状态。
    drag_card: Option<DragCard>,
    drag_deck: Option<DragDeck>,
    drag_source: Option<DragSource>,
    /// 多选中的闪卡笔记 id、上次选中的锚点，以及卡包网格空白处框选状态。
    selected_cards: HashSet<Id>,
    last_card: Option<Id>,
    marquee: Option<Marquee>,
    /// 修饰键（Ctrl/Command, Shift）当前帧与按下瞬间状态。
    mods: (bool, bool),
    press_mods: (bool, bool),
    /// 多选右键「移到…」等待选包落定的节点列表。
    moving_cards: Option<Vec<Id>>,
    /// 刚完成一次拖拽（卡或文件夹），吞掉紧随其后的点击打开事件。
    suppress_click: bool,
    /// AI 草稿只在首页右栏出现。控件按笔记 id 识别，顺序改变时不误收下一张。
    suggest_chip: Option<Rect>,
    suggest_open: bool,
    suggest_cache: Option<(u64, Vec<(Id, kb_ui::Id)>)>,
    /// 卡包规则缓存（按快照版本），避免首页拖拽每帧全库重扫。
    deck_rules: Option<(u64, std::rc::Rc<kb_domain::deck::Decks>)>,
    /// 开着的「移到…」弹层。
    mover: Option<Mover>,
    /// 更换卡包封面时的系统选图弹窗（目标卡包 id + 选图结果通道）。
    cover_pick: Option<(Id, Pick<Option<PathBuf>>)>,
    /// 本帧右侧预览区显示的卡包和卡片节点（给点击 / 右键事件取目标）。
    float_deck: Option<DeckKey>,
    float_nodes: Vec<Id>,
    #[cfg(feature = "shots")]
    pub(crate) first_preview: Option<Rect>,
    /// 「＋」钮、卡包里「⋯」钮的锚点，以及弹出菜单。
    plus_rect: Rect,
    more_rect: Rect,
    plus_menu: Option<PopMenu<PlusAct, ()>>,
    ctx_menu: Option<PopMenu<CtxAct, ()>>,
    /// 卡包起名 / 重命名弹窗、从笔记选卡弹窗。
    prompt: Option<Prompt>,
    picker: Option<Picker>,
    /// 刚点了"新建闪卡"：等 `create` 命令返回新笔记 id 就立刻打开编辑。
    open_created: bool,
    /// 开着的复习页（沉浸，整窗）；None = 首页或卡包页。
    pub session: Option<Study>,
    /// 这次复习是从别的页直接进来的（离开时回那一页，`study_from_page`）。
    from_page: bool,
    /// 揭开答案的方式（设置 `[recall] reveal`，外壳在设置读到 / 改了时写进来）。
    pub reveal: Reveal,
    /// 上一帧的动画时钟：点击、键盘在帧外处理时用它当"现在"。
    now: f64,
    hover: Option<DeckKey>,
    lift: Motion<f32>,
    measure: Measure,
    /// 要发给外壳的副作用（命令请求、打开笔记编辑）。
    effects: Vec<Effect>,
    decks_tag: u64,
    waiting: HashMap<u64, At>,
    rev: Option<u64>,
    /// 卡包页上筛过的卡：（包、排序、筛选、数据换了几次、分钟）不变就不重筛重复制。
    kept: Option<(KeptKey, Vec<Card>)>,
    /// `cards` 换了几次（回答到了、快照换版本清空、截图装上）。
    serial: u64,
}

/// 筛过的卡依赖的东西；分钟：到期按现在算，一分钟内不会变。
#[derive(Clone, PartialEq)]
struct KeptKey {
    deck: DeckKey,
    sort: usize,
    filter: Filter,
    source: Option<String>,
    serial: u64,
    minute: i64,
}

impl Recall {
    pub fn show(&mut self) {
        self.open = true;
        self.inside = None;
    }

    /// 开始复习：Some(包) 是这一包（含子卡包；Some(None) = 未分类），None = 全部。
    pub fn study(&mut self, deck: Option<DeckKey>) {
        let named = deck.and_then(|k| self.decks.get(k));
        let mut path = vec!["闪卡".to_string()];
        match deck {
            None => path.push("今日复习".into()),
            // 从这一包往上走到顶层，再倒过来。
            Some(_) => path.extend(std::iter::successors(named, |d| self.decks.get(Some(d.parent?))).map(|d| d.title.clone()).collect::<Vec<_>>().into_iter().rev()),
        }
        // 「未分类」不是卡包，没有名字可走：路径只有它自己。
        if deck == Some(None) {
            path.push("未分类".into());
        }
        let color = named.map(|d| d.color.clone());
        self.session = Some(Study::new(deck, self.inside, path, color, self.reveal));
        self.from_page = false;
    }

    /// 从别的页（如组件视图）直接进复习：离开时回进来的那页（来源栈），不落在闪卡首页。
    pub fn study_from_page(&mut self, deck: Option<DeckKey>) {
        self.study(deck);
        self.from_page = true;
    }

    /// 复习页开着（外壳按它让导航、聊天退下，Esc 交给它）。
    pub fn studying(&self) -> bool {
        self.open && self.session.is_some()
    }

    /// 离开复习页，回到进来的那页。
    pub fn leave_study(&mut self) {
        if let Some(s) = self.session.take() {
            self.inside = s.from;
            if std::mem::take(&mut self.from_page) {
                self.effects.push(Effect::Back);
            }
        }
    }

    /// 进一包（卡包里的网格）。
    pub fn enter(&mut self, key: DeckKey) {
        self.suggest_open = false;
        self.inside = Some(key);
        self.preview = key;
        self.filter = Filter::All;
        self.selected_source = None;
        self.clear_selection();
        (self.drag_card, self.drag_deck, self.drag_source) = (None, None, None);
        self.close_popups();
    }

    fn clear_selection(&mut self) {
        self.selected_cards.clear();
        self.last_card = None;
        self.marquee = None;
    }

    pub(super) fn drag_nodes(&self, node: Id) -> Vec<Id> {
        if self.selected_cards.contains(&node) {
            let mut nodes: Vec<Id> = self.selected_cards.iter().copied().collect();
            nodes.sort();
            nodes
        } else {
            vec![node]
        }
    }

    fn select_range(&mut self, list: &[Id], to: Id) {
        let Some(end) = list.iter().position(|&id| id == to) else { return };
        let start = self.last_card.and_then(|last| list.iter().position(|&id| id == last)).unwrap_or(end);
        for &id in &list[start.min(end)..=start.max(end)] {
            self.selected_cards.insert(id);
        }
        if self.last_card.is_none() {
            self.last_card = Some(to);
        }
    }

    /// 截图用：直接装上数据（没有知识库时命令发不出去）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn fill(&mut self, decks: DeckList, cards: HashMap<At, Vec<Card>>, rev: u64) {
        (self.decks, self.cards, self.rev) = (decks, cards, Some(rev));
        self.serial += 1;
    }

    /// 截图用：待收卡的小钮中心（没有就是 None）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn suggest_chip_center(&self) -> Option<[f32; 2]> {
        self.suggest_chip.map(|r| [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0])
    }

    /// 截图用：卡包里「＋」「⋯」两个钮这一帧在哪。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn header_buttons(&self) -> [Rect; 2] {
        [self.plus_rect, self.more_rect]
    }

    /// 截图用：在开着的「移到…」弹层里当作打了这些字。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn search_move(&mut self, q: &str) {
        if let Some(m) = self.mover.as_mut() {
            m.set_query(q);
        }
    }

    /// 打开「移到…」弹层。
    pub fn ask_move(&mut self, what: Moving) {
        self.mover = Some(Mover::open(what));
    }

    fn send(&mut self, req: Request) {
        self.effects.push(Effect::Send(req));
    }

    /// 从卡包里返回：子卡包回到上一层，别的回首页。
    fn go_up(&mut self) {
        let parent = self.inside.flatten().and_then(|k| self.decks.get(Some(k))?.parent);
        self.inside = parent.map(Some);
        // 页面上看不出开着哪档筛选，不能带着它进另一层。
        self.filter = Filter::All;
        self.selected_source = None;
        self.clear_selection();
        (self.drag_card, self.drag_deck, self.drag_source) = (None, None, None);
    }

    fn close_popups(&mut self) {
        self.mover = None;
        self.close_menus();
    }

    /// 弹窗（起名、选卡、移到…）开着。
    fn modal_open(&self) -> bool {
        self.prompt.is_some() || self.picker.is_some() || self.mover.is_some()
    }

    /// 新建闪卡：在首页建进「未分类」，在卡包里建进当前卡包，建完立刻打开编辑。
    fn create_card(&mut self, target: DeckKey) {
        let mut props = String::from("flashcard: true");
        if let Some(did) = target {
            props.push_str(&format!("\ndeck: {did}"));
        } else {
            self.preview = None;
        }
        self.open_created = true;
        self.send(Request::act("create", json!({ "title": "", "props": props })));
    }

    /// 要这一包这一档排序的卡（还没有、也没在等就发 `deck_cards`）。
    fn want(&mut self, key: DeckKey, sort: usize, within: Within) -> Option<&Vec<Card>> {
        let at = (key, sort, within);
        if !self.cards.contains_key(&at) && !self.waiting.values().any(|&v| v == at) {
            let tag = next_tag();
            self.waiting.insert(tag, at);
            let mut args = json!({ "deck": key, "sort": SORTS[sort].0 });
            if let Some(w) = within.arg() {
                args["created"] = json!(w);
            }
            self.send(Request::Read("deck_cards", args, tag));
        }
        self.cards.get(&at)
    }

    /// 快照换了版本：数全部重取，并清空旧版本待回表避免脏回包污染新缓存。
    fn sync(&mut self, rev: u64) {
        if self.rev != Some(rev) {
            self.rev = Some(rev);
            self.cards.clear();
            self.sources.clear();
            self.waiting.clear();
            self.serial += 1;
            self.decks_tag = next_tag();
            self.send(Request::Read("decks", json!({}), self.decks_tag));
        }
    }

    /// 首页左侧看得见的文件夹：仅列真实卡包（取消左侧「未分类」文件夹，未分类默认直接展示在右栏）。
    fn shown(&self) -> Vec<Deck> {
        self.decks.top().filter(|d| d.key.is_some()).cloned().collect()
    }

    fn subs(&self, parent: Id) -> Vec<Deck> {
        self.decks.subs(parent).cloned().collect()
    }

    /// 按快照版本缓存 `Decks::read`，供拖拽判定与多选搬卡复用。
    pub(super) fn rules(&mut self, snap: &kb_domain::Snapshot) -> std::rc::Rc<kb_domain::deck::Decks> {
        match &self.deck_rules {
            Some((rev, r)) if *rev == snap.rev => r.clone(),
            _ => {
                let r = std::rc::Rc::new(kb_domain::deck::Decks::read(snap));
                self.deck_rules = Some((snap.rev, r.clone()));
                r
            }
        }
    }

}

impl Overlay for Recall {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        self.open = false;
        self.from_page = false;
        self.selected_source = None;
        self.clear_selection();
        (self.drag_card, self.drag_deck, self.drag_source) = (None, None, None);
        self.moving_cards = None;
        self.suggest_open = false;
        self.close_popups();
        (self.prompt, self.picker) = (None, None);
    }

    fn blur(&mut self) {
        self.close_popups();
        (self.prompt, self.picker) = (None, None);
    }

    fn undo(&self) -> bool {
        !self.studying() && self.prompt.is_none() && self.picker.is_none() && self.mover.is_none()
    }

    /// 复习中 Ctrl+Z：撤最近一次评分并回到那张（study.rs `undo_last`）；没得撤也吞掉，免得撤掉复习外的别的改动。
    fn undo_own(&mut self) -> bool {
        self.session.as_mut().is_some_and(|s| {
            s.undo_last();
            true
        })
    }

    /// 画一帧；返回还有没有过渡在跑。
    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        self.sync(f.snap.rev);
        self.now = f.now;
        self.suppress_click = false;
        if let Some((did, mut pick)) = self.cover_pick.take() {
            if let Some(chosen) = pick.take() {
                if let Some(file) = chosen {
                    self.send(Request::SetDeckCover { deck: did, file });
                }
            } else {
                self.cover_pick = Some((did, pick));
            }
        }
        if let Some(s) = self.session.as_mut() {
            return s.frame(ui, &study::Frame { theme: f.theme, snap: f.snap, win: f.win, input: f.input, dpr: f.dpr, now: f.now });
        }
        let (theme, d) = (f.theme, f.dpr);
        let shown = self.shown();
        let inside = self.inside.and_then(|k| self.decks.get(k).cloned());
        if self.inside.is_some() && inside.is_none() {
            // 当前包刚被删掉：退回首页。
            self.inside = None;
        }
        if let Some(deck) = &inside {
            let active_source = deck.key.is_none().then(|| self.selected_source.clone()).flatten();
            let key = KeptKey { deck: deck.key, sort: self.sort, filter: self.filter, source: active_source.clone(), serial: self.serial, minute: f.unix / 60 };
            if self.kept.as_ref().is_none_or(|(k, _)| *k != key) {
                let keep = self.filter;
                let allowed: Option<HashSet<Id>> = active_source.as_deref().and_then(|skey| {
                    self.sources
                        .get(&(None, self.sort, Within::All))
                        .and_then(|list| list.iter().find(|g| g.key == skey))
                        .map(|g| g.nodes.iter().copied().collect())
                });
                let cards = self.want(deck.key, self.sort, Within::All).map_or_else(Vec::new, |c| {
                    c.iter()
                        .filter(|c| keep.keeps(c, f.unix) && allowed.as_ref().is_none_or(|set| set.contains(&c.node)))
                        .cloned()
                        .collect()
                });
                self.kept = Some((key, cards));
            }
        }
        let subs = inside.as_ref().and_then(|k| k.key).map_or_else(Vec::new, |k| self.subs(k));
        let inbox_sources: Vec<SourceGroup> = if inside.as_ref().is_some_and(|k| k.key.is_none()) {
            self.sources.get(&(None, self.sort, Within::All)).cloned().unwrap_or_default()
        } else {
            Vec::new()
        };
        let sub_widths = if inside.as_ref().is_some_and(|k| k.key.is_none()) {
            grid::source_widths(ui, theme, &mut self.measure, &inbox_sources, d)
        } else {
            grid::sub_widths(ui, theme, &mut self.measure, &subs, d)
        };
        let (menu_open, modal_open) = (self.menu_open(), self.modal_open());
        if f.input.pressed {
            self.press_mods = (self.mods.0, self.mods.1 || f.input.shift);
        }
        // 先收掉点击菜单外的按下。
        if f.input.pressed
            && let Some(q) = f.pointer
        {
            self.eat_press(q);
        }
        let mine: Vec<Card> = self.kept.as_ref().filter(|_| inside.is_some()).map_or_else(Vec::new, |(_, c)| c.clone());
        let p = place::places(theme, f.area, d, shown.len(), &sub_widths);

        let mut busy = false;
        let mut ask = Asked::default();

        if let Some(deck) = &inside {
            (self.drag_deck, self.drag_source) = (None, None);
            let active = (!menu_open && !modal_open).then_some(f.pointer).flatten();
            let (dragging_card, _, _) = self.advance_drags(f, active);
            self.hold_grab(ui, f, dragging_card || self.marquee.is_some());
            let dragging_nodes: Vec<Id> = self.drag_card.as_ref().filter(|dc| dc.dragging).map(|dc| dc.nodes.clone()).unwrap_or_default();
            let marquee_rect = self.marquee.as_ref().filter(|m| m.moved).map(Marquee::rect);
            let view = grid::View {
                deck,
                subs: &subs,
                sources: &inbox_sources,
                selected_source: self.selected_source.as_deref(),
                selected_cards: &self.selected_cards,
                dragging_nodes: &dragging_nodes,
                dragging_card,
                marquee: marquee_rect,
                cards: &mine,
                now: f.unix,
                input: f.input,
                pointer: active,
            };
            let drawn = grid::draw(ui, theme, &mut self.measure, &view, &p, d);
            (self.more_rect, self.plus_rect) = (drawn.more, drawn.plus);
            if let Some((idx, r)) = drawn.pressed_card
                && self.drag_card.is_none()
                && let Some(pt) = active
                && let Some(c) = mine.get(idx)
            {
                let nodes = self.drag_nodes(c.node);
                self.drag_card = Some(DragCard::press(c, nodes, &deck.color, deck.key, pt, r));
            } else if drawn.pressed_empty
                && self.marquee.is_none()
                && let Some(pt) = active
            {
                let (ctrl, shift) = (self.press_mods.0 || self.mods.0, self.press_mods.1 || self.mods.1 || f.input.shift);
                let base = if ctrl || shift { self.selected_cards.clone() } else { HashSet::new() };
                self.marquee = Some(Marquee { start: pt, now: pt, base, moved: false });
            }
            if let Some(mut m) = self.marquee.take() {
                if f.input.down {
                    if let Some(pt) = f.pointer {
                        m.now = [pt[0].clamp(p.grid[0], p.grid[2]), pt[1].clamp(p.grid[1], p.grid[3])];
                    }
                    if crate::press::beyond(m.start, m.now, theme, d) {
                        m.moved = true;
                    }
                    if m.moved {
                        self.suppress_click = true;
                        let mr = m.rect();
                        self.selected_cards = m.base.clone();
                        for (i, c) in mine.iter().enumerate() {
                            if kb_scene::draw::overlaps(p.card(i, drawn.scroll_top), mr, 0.0) {
                                self.selected_cards.insert(c.node);
                            }
                        }
                    }
                    self.marquee = Some(m);
                } else if m.moved {
                    self.suppress_click = true;
                    if self.last_card.is_none_or(|cid| !self.selected_cards.contains(&cid)) {
                        self.last_card = self.selected_cards.iter().next().copied();
                    }
                } else {
                    self.selected_cards = m.base;
                    if self.selected_cards.is_empty() {
                        self.last_card = None;
                    }
                }
            }
            self.finish_drags(f, drawn.drop_target, false);
            self.draw_ghosts(ui, f);
            if let Some(k) = drawn.right_sub.and_then(|i| subs.get(i))
                && let Some(pt) = f.pointer
            {
                ask.deck = Some(([pt[0], pt[1], pt[0], pt[1]], k.clone()));
            }
            if let Some(s) = drawn.right_source.and_then(|i| inbox_sources.get(i))
                && let Some(pt) = f.pointer
            {
                ask.source = Some(([pt[0], pt[1], pt[0], pt[1]], s.clone()));
            }
            if let Some((r, idx)) = drawn.right_card
                && let Some(c) = mine.get(idx)
            {
                ask.card = Some((r, c.clone()));
            }
        } else {
            busy = self.frame_home(ui, f, &shown, &p, &mut ask);
        }

        if let Some((r, c)) = ask.card {
            let pt = f.pointer.unwrap_or([r[0], r[1]]);
            self.open_card_menu(f.snap, [pt[0], pt[1], pt[0], pt[1]], &c);
        }
        if let Some((r, deck)) = ask.deck {
            self.open_deck_menu(theme, f.snap, r, &deck, false);
        }
        if let Some((r, src)) = ask.source {
            self.open_source_menu(r, src);
        }

        // 所有弹出菜单与弹窗一律画在最顶层，绝不被下面的按钮或筛选条遮住。
        if let Some(m) = self.plus_menu.as_mut() {
            m.frame(ui, theme, d, f.area);
        }
        if let Some(m) = self.ctx_menu.as_mut() {
            m.frame(ui, theme, d, f.area);
        }
        if let Some(m) = self.mover.as_mut() {
            m.frame(ui, theme, &mut self.measure, d, f.win, f.snap, &self.decks, f.pointer);
        }
        if let Some(pr) = self.prompt.as_mut() {
            pr.frame(ui, theme, f.win, d);
        }
        if let Some(pk) = self.picker.as_mut() {
            busy |= pk.frame(ui, theme, f.snap, f.win, d);
        }
        busy
    }
    /// 这一帧的点击：新建菜单、右键菜单、弹窗、文件夹、右侧预览、卡包内操作。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        if let Some(s) = self.session.as_mut() {
            s.handle(events, self.now);
            if s.leave {
                self.leave_study();
            }
            return;
        }
        if let Some(pr) = self.prompt.as_mut() {
            pr.handle(events);
            self.finish_prompt();
            return;
        }
        if let Some(pk) = self.picker.as_mut() {
            let deck = pk.deck;
            let added = pk.handle(events);
            let close = pk.close;
            for nid in added {
                match deck {
                    Some(did) => self.send(Request::act("flashcard", json!({ "nodes": [nid], "on": true, "deck": did }))),
                    None => {
                        self.send(Request::act("flashcard", json!({ "nodes": [nid], "on": true })));
                        self.send(Request::act("deck_move", json!({ "cards": [nid] })));
                    }
                }
            }
            if close {
                self.picker = None;
            }
            return;
        }
        if let Some(m) = self.mover.as_mut() {
            let picked = m.handle(events, f.snap);
            if !m.is_open() {
                self.mover = None;
            }
            if let Some(mut args) = picked {
                if let Some(_nodes) = self.moving_cards.take() {
                    if !args["cards"].is_array() {
                        args["cards"] = json!(_nodes);
                    }
                    self.clear_selection();
                }
                self.send(Request::act("deck_move", args));
            } else if self.mover.is_none() {
                self.moving_cards = None;
            }
            return;
        }
        if self.handle_menus(events, f) {
            return;
        }

        let shown = self.shown();
        let grid_nodes: Vec<Id> = self.kept.as_ref().map_or_else(Vec::new, |(_, c)| c.iter().map(|c| c.node).collect());
        let (ctrl, shift) = (self.press_mods.0 || self.mods.0, self.press_mods.1 || self.mods.1 || f.input.shift);
        for e in events {
            self.suggest_event(e);
            match *e {
                Event::Clicked(i) if i == id("plus") => self.open_plus_home(),
                Event::Clicked(i) if i == id("deck_add") => {
                    if let Some(k) = self.inside {
                        self.open_plus_deck(k);
                    }
                }
                Event::Clicked(i) if i == id("today") => self.study(None),
                Event::Clicked(i) if i == id("start") => {
                    if let Some(k) = self.inside {
                        self.study(Some(k));
                    }
                }
                Event::Clicked(i) if i == id("deck_more") => {
                    if let Some(deck) = self.inside.and_then(|k| self.decks.get(k).cloned()) {
                        // 「未分类」没有卡包操作，只有筛选、排序两列。
                        self.open_deck_menu(f.theme, f.snap, self.more_rect, &deck, true);
                    }
                }
                Event::Clicked(i) if i == id("deck_rename") => {
                    if let Some(Some(did)) = self.inside {
                        self.rename_deck(did);
                    }
                }
                Event::Clicked(i) if i == id("back") => {
                    self.go_up();
                    self.close_popups();
                }
                Event::Clicked(i) if i == id("float_head") => {
                    if let Some(k) = self.float_deck {
                        self.enter(k);
                    }
                }
                Event::Clicked(i) if i == id("float_unclassified") => {
                    self.preview = None;
                    self.leave_at = None;
                }
                Event::Clicked(i) => {
                    let subs = self.inside.flatten().map_or_else(Vec::new, |k| self.subs(k));
                    let sources_len = self.sources.get(&(None, self.sort, Within::All)).map_or(0, Vec::len);
                    if let Some(n) = (0..shown.len()).find(|&n| i == id("folder").child(n)) {
                        if !self.suppress_click {
                            self.enter(shown[n].key);
                        }
                    } else if let Some(n) = (0..subs.len()).find(|&n| i == id("sub").child(n)) {
                        if !self.suppress_click {
                            self.enter(subs[n].key);
                        }
                    } else if let Some(n) = (0..sources_len).find(|&n| i == id("source").child(n)) {
                        if let Some(src) = self.sources.get(&(None, self.sort, Within::All)).and_then(|v| v.get(n)).cloned() {
                            if self.selected_source.as_deref() == Some(src.key.as_str()) {
                                self.selected_source = None;
                            } else {
                                self.selected_source = Some(src.key);
                            }
                        }
                    } else if !self.suppress_click
                        && let Some(n) = (0..self.home_sources.len()).find(|&n| i == id("home_source").child(n))
                    {
                        let src = self.home_sources[n].clone();
                        let double = self.last_source_click.take().is_some_and(|(k, t)| k == src.key && self.now - t <= crate::interact::DOUBLE_CLICK.as_secs_f64());
                        if double {
                            self.enter(None);
                            self.selected_source = Some(src.key);
                        } else {
                            if self.selected_source.as_deref() == Some(src.key.as_str()) {
                                self.selected_source = None;
                            } else {
                                self.selected_source = Some(src.key.clone());
                            }
                            self.last_source_click = Some((src.key, self.now));
                        }
                    } else if let Some(n) = (0..WITHINS.len()).find(|&n| i == id("time_range").child(n)) {
                        self.time_range = WITHINS[n].0;
                    } else if !self.suppress_click
                        && let Some(n) = (0..self.float_nodes.len()).find(|&n| i == id("float_card").child(n))
                    {
                        let node = self.float_nodes[n];
                        if ctrl {
                            if !self.selected_cards.remove(&node) {
                                self.selected_cards.insert(node);
                            }
                            self.last_card = Some(node);
                        } else if shift {
                            let list = self.float_nodes.clone();
                            self.select_range(&list, node);
                        } else {
                            self.effects.push(Effect::Open(node, Origin::Note));
                        }
                    } else if !self.suppress_click
                        && let Some(n) = (0..grid_nodes.len()).find(|&n| i == id("grid_card").child(n))
                    {
                        let node = grid_nodes[n];
                        if ctrl {
                            if !self.selected_cards.remove(&node) {
                                self.selected_cards.insert(node);
                            }
                            self.last_card = Some(node);
                        } else if shift {
                            self.select_range(&grid_nodes, node);
                        } else {
                            self.effects.push(Effect::Open(node, Origin::Note));
                        }
                    }
                }
                _ => {}
            }
        }
        if !f.input.down {
            self.press_mods = (false, false);
        }
    }

    /// 复习页和弹窗的输入框（egui 的字画在 kb-ui 上面）。
    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        self.mods = ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift));
        if let Some(s) = self.session.as_mut() {
            s.fields(ctx, f.theme, f.dpr, self.now);
            // 小窗开着：键盘归小窗，复习快捷键让路（Esc 先关小窗，escape.rs）。
            if !f.floats {
                s.keys(ctx, self.now);
            }
            return;
        }
        if let Some(m) = self.mover.as_mut() {
            m.field(ctx, f.theme, f.dpr);
            // Esc 在弹层自己里收起。
            if !m.is_open() {
                self.mover = None;
            }
        }
        if let Some(pr) = self.prompt.as_mut() {
            pr.field(ctx, f.theme, f.dpr);
            self.finish_prompt();
        } else if let Some(pk) = self.picker.as_mut() {
            pk.field(ctx, f.theme, f.dpr);
            if pk.close {
                self.picker = None;
            }
        }
    }

    fn take(&mut self) -> Vec<Effect> {
        let session = self.session.as_mut().map(Study::take_requests).unwrap_or_default();
        let peeks = self.session.as_mut().map(Study::take_peeks).unwrap_or_default();
        self.effects.drain(..).chain(session.into_iter().map(Effect::Send)).chain(peeks.into_iter().map(Effect::Peek)).collect()
    }

    /// 命令线程回来的只读 / 写入回答（按代际标签过滤旧会话 / 旧版本过期回包）。
    fn reply(&mut self, name: &str, v: &Value, tag: u64) {
        match name {
            "review_queue" | "card" | "review" | "undo" => {
                if let Some(s) = self.session.as_mut() {
                    s.reply(name, v, tag);
                }
            }
            "decks" if tag == self.decks_tag => self.decks = DeckList::read(v),
            "deck_cards" => {
                if let Some(at) = self.waiting.remove(&tag) {
                    self.cards.insert(at, data::cards(v));
                    if at.0.is_none() {
                        let srcs = data::sources(v);
                        if let Some(sel) = &self.selected_source
                            && !srcs.iter().any(|s| &s.key == sel)
                        {
                            self.selected_source = None;
                        }
                        self.sources.insert(at, srcs);
                    }
                    self.serial += 1;
                }
            }
            "create" => {
                if std::mem::take(&mut self.open_created)
                    && let Some(nid) = v["id"].as_str().and_then(|s| s.parse::<Id>().ok())
                {
                    self.effects.push(Effect::Open(nid, Origin::Note));
                }
            }
            _ => {}
        }
    }

    /// Esc：依次收弹窗、收待收闪卡弹层、收菜单、离开复习页、从卡包退回首页。
    fn back(&mut self) -> bool {
        if self.cancel_drag() { return true; }
        if self.prompt.take().is_some() || self.picker.take().is_some() || self.mover.take().is_some() {
            return true;
        }
        if self.suggest_open {
            self.suggest_open = false;
            return true;
        }
        if self.plus_menu.as_mut().is_some_and(PopMenu::close) || self.ctx_menu.as_mut().is_some_and(PopMenu::close) {
            return true;
        }
        if self.studying() {
            self.leave_study();
        } else if self.inside.is_some() {
            self.go_up();
        } else {
            return false;
        }
        true
    }
}

impl Recall {
    fn finish_prompt(&mut self) {
        let Some(pr) = self.prompt.as_ref() else { return };
        if pr.cancel {
            self.prompt = None;
            return;
        }
        if pr.submit {
            let title = pr.text.trim().to_string();
            let kind = pr.kind;
            self.prompt = None;
            if title.is_empty() {
                return;
            }
            match kind {
                PromptKind::CreateDeck => self.send(Request::act("deck_create", json!({ "title": title }))),
                PromptKind::CreateSubDeck(parent) => self.send(Request::act("deck_create", json!({ "title": title, "parent": parent }))),
                PromptKind::RenameDeck(did) => self.send(Request::act("deck_edit", json!({ "deck": did, "title": title }))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::Snapshot;
    use kb_ui::Event;

    use super::*;

    #[test]
    fn suggest_open_escapes_and_resets_and_mixed_mover_and_source_drag_work() {
        // 1. Esc 先关 suggest_open，close() 重置 suggest_open = false。
        let mut r = Recall::default();
        r.open = true;
        r.suggest_open = true;
        assert!(r.back());
        assert!(!r.suggest_open);
        r.suggest_open = true;
        r.close();
        assert!(!r.suggest_open);

        // 2. 父子混排多选搬卡：即使右键锚定卡已在目标包，只要选中集有其他包的卡就正常发出 deck_move。
        let snap = Snapshot::default();
        let mut m = Mover::open(Moving::Cards(vec![(Id(1), Some(Id(10))), (Id(2), Some(Id(20)))], Some(Id(10))));
        let picked = m.handle(&[Event::Clicked(kb_ui::Id::new("recall_mover").part("pick"))], &snap);
        assert!(picked.is_none());
        // 通过 tiles 直接模拟点击“放在这里”（Id(10)）。
        let mut m2 = Mover::open(Moving::Cards(vec![(Id(1), Some(Id(10))), (Id(2), Some(Id(20)))], Some(Id(10))));
        m2.tiles_for_test(vec![Some(Id(10))]);
        let args = m2.handle(&[Event::Clicked(super::mover_tiles::id(0))], &snap).expect("应正常发出 deck_move");
        assert_eq!(args["deck"], json!(Id(10)));
        assert_eq!(args["cards"], json!([Id(2)]));
    }
}
