//! 闪卡页（restyle-v3.md P12b，ui-redesign.md「闪卡规矩」）：盖住白板露出来的那块（聊天面板留着）。
//! 首页：左栏卡包文件夹，右栏锁定预览当前包（微歪斜卡片，点卡直接打开编辑、点标题进卡包，悬停切换但不窜回）；
//! 单击文件夹 = 进卡包，右键文件夹 = 重命名 / 换颜色 / 移到… / 删除卡包，把一个文件夹拖到另一个上 = 放进去；
//! 右上 ＋ 建卡包（先起名）或新建闪卡（进「未分类」并打开编辑）。卡包按建包先后排。
//! 卡包里：顶行「⋯」（卡包操作、筛选、排序）、「＋」（新建闪卡、从笔记选卡、新建子卡包）、「开始复习」（本包到期 + 新卡）；
//! 卡包层数不限：有子卡包就在下面出一排（右键同文件夹），返回每次回上一层；
//! 网格里的卡片可左键打开编辑、右键编辑、「移到…」或取消闪卡。

mod data;
mod dialogs;
mod floats;
mod folder;
mod grid;
mod mover;
mod mover_tiles;
mod place;
mod study;
mod study_card;
mod study_data;
mod study_end;
mod study_place;

use std::{collections::HashMap, path::PathBuf};

use chrono::{Local, TimeZone};
use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Event, Flags, Icon, Ui, geom::contains};
use serde_json::{Value, json};

pub use data::{Card, Deck, DeckKey, Decks};
pub use dialogs::Picker;
use dialogs::{Prompt, PromptKind};
use grid::{FILTERS, Filter, SORTS};
use mover::Mover;
pub use mover::Moving;
pub use study::{Grade, Reveal, Study};
pub use study_data::{Ask, Face, Kind, rich};

use crate::{
    image_pick::Pick,
    layers::COVER,
    measure::Measure,
    ops::{next_tag, Request},
    overlays::{Effect, Overlay, PageIn},
    page_view::Origin,
    paint,
    pop_menu::{Col, PopMenu, Row, column},
};

/// 「＋」钮弹出的新建菜单（首页和卡包里共用）。
#[derive(Clone, Copy)]
enum PlusAct {
    /// 新建闪卡，进这一包。
    Card(DeckKey),
    /// 从笔记选卡，加进这一包。
    Pick(DeckKey),
    Deck,
    SubDeck(Id),
}

/// 「⋯」菜单和卡包、卡片右键菜单的动作。
#[derive(Clone, Copy)]
enum CtxAct {
    RenameDeck(Id),
    SetCover(Id),
    ClearCover(Id),
    ColorDeck(Id, usize),
    MoveDeck(Id),
    DeleteDeck(Id),
    EditCard(Id),
    MoveCard(Id, DeckKey),
    UnmarkCard(Id),
    Show(Filter),
    Sort(usize),
}

/// 右侧未分类闪卡的时间筛选档位。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum TimeRange {
    #[default]
    All,
    Today,
    Week,
    Month,
}

const TIME_RANGES: [(TimeRange, &str); 4] = [
    (TimeRange::All, "全部"),
    (TimeRange::Today, "今天"),
    (TimeRange::Week, "近7天"),
    (TimeRange::Month, "近30天"),
];

impl TimeRange {
    fn keeps(self, created_ts: i64, now: i64) -> bool {
        match self {
            TimeRange::All => true,
            TimeRange::Today => {
                let start = Local
                    .timestamp_opt(now, 0)
                    .single()
                    .and_then(|dt| dt.date_naive().and_hms_opt(0, 0, 0))
                    .and_then(|naive| Local.from_local_datetime(&naive).earliest())
                    .map(|dt| dt.timestamp())
                    .unwrap_or(now - 86_400);
                created_ts >= start
            }
            TimeRange::Week => created_ts >= now - 7 * 86_400,
            TimeRange::Month => created_ts >= now - 30 * 86_400,
        }
    }
}

/// 从右侧预览区拖向左侧卡包文件夹的一张闪卡。
struct DragCard {
    card: Card,
    color: String,
    from_deck: DeckKey,
    start: [f32; 2],
    grab: [f32; 2],
    size: [f32; 2],
    dragging: bool,
}

/// 首页里拖着的一个文件夹（拖到另一个上 = 放进去）。
struct DragDeck {
    deck: Deck,
    start: [f32; 2],
    grab: [f32; 2],
    size: [f32; 2],
    dragging: bool,
}

/// 按下后指针挪开了这么远才算拖（卡和文件夹同一条），不到就还是点击。
fn pulled(from: [f32; 2], to: [f32; 2], d: f32) -> bool {
    (to[0] - from[0]).hypot(to[1] - from[1]) > 5.0 * d
}

/// 切换右栏预览卡包时的过渡时长（秒）：旧卡原地淡出，新卡从右侧平缓滑入淡入。
const SWITCH_SECS: f64 = 0.36;
/// 鼠标离开左侧卡包文件夹后退回默认「未分类」前的短暂防抖窗口（秒），避免斜着移向右侧预览区时闪烁。
const LEAVE_GRACE_SECS: f64 = 0.16;

/// 闪卡页里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("recall").part(name)
}

/// 首页 n 个文件夹各在哪（截图按它把指针放到某一包上）。
pub fn folder_rects(theme: &Theme, area: Rect, dpr: f32, n: usize) -> Vec<Rect> {
    place::places(theme, area, dpr, n, &[]).folders
}

#[derive(Default)]
pub struct Recall {
    /// 开着（导航点了"闪卡"）。
    pub open: bool,
    pub decks: Decks,
    /// 每包、每种排序的卡（`deck_cards` 的回答）；快照换了版本全部作废。
    pub cards: HashMap<(DeckKey, usize), Vec<Card>>,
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
    time_range: TimeRange,
    /// 右栏上一次渲染对应的 (卡包, 时间档)，变化时触发旧卡原地淡出 + 新卡右侧滑入过渡。
    shown_key: (DeckKey, TimeRange),
    switch_start: f64,
    last_float_prims: Vec<Prim>,
    fade_out_prims: Vec<Prim>,
    /// 从右侧拖拽卡片到左侧卡包的状态。
    drag_card: Option<DragCard>,
    drag_deck: Option<DragDeck>,
    /// 刚完成一次拖拽（卡或文件夹），吞掉紧随其后的点击打开事件。
    suppress_click: bool,
    /// 开着的「移到…」弹层。
    mover: Option<Mover>,
    /// 更换卡包封面时的系统选图弹窗（目标卡包 id + 选图结果通道）。
    cover_pick: Option<(Id, Pick<Option<PathBuf>>)>,
    /// 本帧右侧预览区显示的卡包和卡片节点（给点击 / 右键事件取目标）。
    float_deck: Option<DeckKey>,
    float_nodes: Vec<Id>,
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
    waiting: HashMap<u64, (DeckKey, usize)>,
    rev: Option<u64>,
    /// 卡包页上筛过的卡：（包、排序、筛选、数据换了几次、分钟）不变就不重筛重复制。
    kept: Option<(KeptKey, Vec<Card>)>,
    /// `cards` 换了几次（回答到了、快照换版本清空、截图装上）。
    serial: u64,
}

/// 筛过的卡依赖的东西；分钟：到期按现在算，一分钟内不会变。
#[derive(Clone, Copy, PartialEq)]
struct KeptKey {
    deck: DeckKey,
    sort: usize,
    filter: Filter,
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
        // 从这一包往上走到顶层，再倒过来。
        let mut chain: Vec<String> = std::iter::successors(named, |d| self.decks.get(Some(d.parent?))).map(|d| d.title.clone()).collect();
        if chain.is_empty() {
            chain.push("未分类".to_string());
        }
        path.extend(chain.into_iter().rev());
        let color = named.map(|d| d.color.clone());
        self.session = Some(Study::new(deck, self.inside, path, color, self.reveal));
    }

    /// 从别处直接开始复习（页面的“闪卡待复习”）之前：这页还没读过卡包时先垫上手里这份，复习页的路径和颜色从它取。
    pub fn seed(&mut self, decks: &Decks) {
        if self.rev.is_none() {
            self.decks = decks.clone();
        }
    }

    /// 复习页开着（外壳按它让导航、聊天退下，Esc 交给它）。
    pub fn studying(&self) -> bool {
        self.session.is_some()
    }

    /// 离开复习页，回到进来的那页。
    pub fn leave_study(&mut self) {
        if let Some(s) = self.session.take() {
            self.inside = s.from;
        }
    }

    /// 进一包（卡包里的网格）。
    pub fn enter(&mut self, key: DeckKey) {
        self.inside = Some(key);
        self.preview = key;
        self.filter = Filter::All;
        self.close_popups();
    }

    /// 截图用：直接装上数据（没有知识库时命令发不出去）。
    pub fn fill(&mut self, decks: Decks, cards: HashMap<(DeckKey, usize), Vec<Card>>, rev: u64) {
        (self.decks, self.cards, self.rev) = (decks, cards, Some(rev));
        self.serial += 1;
    }

    /// 截图用：卡包里「＋」「⋯」两个钮这一帧在哪。
    pub fn header_buttons(&self) -> [Rect; 2] {
        [self.plus_rect, self.more_rect]
    }

    /// 截图用：在开着的「移到…」弹层里当作打了这些字。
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
    }

    fn close_popups(&mut self) {
        self.mover = None;
        if let Some(m) = self.plus_menu.as_mut() {
            m.close();
        }
        if let Some(m) = self.ctx_menu.as_mut() {
            m.close();
        }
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
        self.send(Request::Act("create", json!({ "title": "", "props": props })));
    }

    /// 一个卡包的菜单列：操作、颜色。
    fn deck_cols(theme: &Theme, snap: &Snapshot, deck: &Deck) -> Vec<Col<CtxAct>> {
        let Some(did) = deck.key else { return Vec::new() };
        let mut rows = vec![
            Row { act: CtxAct::RenameDeck(did), icon: Some(Icon::Pen), label: "重命名".into(), selected: false },
            Row { act: CtxAct::SetCover(did), icon: Some(Icon::Image), label: "更换封面".into(), selected: false },
        ];
        if deck.cover.is_some() {
            rows.push(Row { act: CtxAct::ClearCover(did), icon: Some(Icon::Reset), label: "恢复默认封面".into(), selected: false });
        }
        if mover::has_target(snap, did) {
            rows.push(Row { act: CtxAct::MoveDeck(did), icon: Some(Icon::FolderMove), label: "移到…".into(), selected: false });
        }
        rows.push(Row { act: CtxAct::DeleteDeck(did), icon: Some(Icon::Trash), label: "删除卡包".into(), selected: false });
        let acts = Col { head: "卡包", rows };
        let colors = Col {
            head: "颜色",
            rows: theme
                .recall
                .deck_colors
                .iter()
                .enumerate()
                .map(|(i, c)| Row { act: CtxAct::ColorDeck(did, i), icon: None, label: c.name.clone(), selected: deck.color == c.id })
                .collect(),
        };
        vec![acts, colors]
    }

    /// 卡包里「⋯」的另外两列：筛选、排序，当前档标着。
    fn view_cols(&self) -> [Col<CtxAct>; 2] {
        let show = FILTERS.iter().map(|&(f, name)| Row { act: CtxAct::Show(f), icon: None, label: name.into(), selected: f == self.filter }).collect();
        let sort = SORTS
            .iter()
            .zip([Icon::Reset, Icon::History])
            .enumerate()
            .map(|(i, (&(_, name), icon))| Row { act: CtxAct::Sort(i), icon: Some(icon), label: name.into(), selected: i == self.sort })
            .collect();
        [Col { head: "筛选", rows: show }, Col { head: "排序", rows: sort }]
    }

    fn open_ctx(&mut self, anchor: Rect, cols: Vec<Col<CtxAct>>) {
        self.ctx_menu.get_or_insert_with(|| PopMenu::new("recall_ctx_menu")).open(anchor, cols, None, ());
    }

    fn open_plus(&mut self, rows: Vec<Row<PlusAct>>) {
        let anchor = self.plus_rect;
        self.plus_menu.get_or_insert_with(|| PopMenu::new("recall_plus_menu")).open(anchor, column(rows), None, ());
    }

    /// 打开闪卡操作菜单（编辑、移到别的卡包 / 未分类、取消闪卡）。
    fn open_card_menu(&mut self, anchor: Rect, card: &Card) {
        let mut rows = vec![Row { act: CtxAct::EditCard(card.node), icon: Some(Icon::Pen), label: "编辑卡片".into(), selected: false }];
        // 已经在「未分类」又一个卡包都没有：没别处可去。
        if card.deck.is_some() || self.decks.list.iter().any(|d| d.key.is_some()) {
            rows.push(Row { act: CtxAct::MoveCard(card.node, card.deck), icon: Some(Icon::FolderMove), label: "移到…".into(), selected: false });
        }
        rows.push(Row { act: CtxAct::UnmarkCard(card.node), icon: Some(Icon::Trash), label: "取消闪卡".into(), selected: false });
        self.open_ctx(anchor, vec![Col { head: "闪卡", rows }]);
    }

    /// 要这一包这一档排序的卡（还没有、也没在等就发 `deck_cards`）。
    fn want(&mut self, key: DeckKey, sort: usize) -> Option<&Vec<Card>> {
        let at = (key, sort);
        if !self.cards.contains_key(&at) && !self.waiting.values().any(|&v| v == at) {
            let tag = next_tag();
            self.waiting.insert(tag, at);
            self.send(Request::ReadTagged("deck_cards", json!({ "deck": key, "sort": SORTS[sort].0 }), tag));
        }
        self.cards.get(&at)
    }

    /// 快照换了版本：数全部重取，并清空旧版本待回表避免脏回包污染新缓存。
    fn sync(&mut self, rev: u64) {
        if self.rev != Some(rev) {
            self.rev = Some(rev);
            self.cards.clear();
            self.waiting.clear();
            self.serial += 1;
            self.decks_tag = next_tag();
            self.send(Request::ReadTagged("decks", json!({}), self.decks_tag));
        }
    }

    /// 首页左侧看得见的文件夹：仅列真实卡包（取消左侧「未分类」文件夹，未分类默认直接展示在右栏）。
    fn shown(&self) -> Vec<Deck> {
        self.decks.top().filter(|d| d.key.is_some()).cloned().collect()
    }

    fn subs(&self, parent: Id) -> Vec<Deck> {
        self.decks.subs(parent).cloned().collect()
    }

    /// 构造右栏展示用的未分类卡包摘要（即便目前没有未分类闪卡也能平稳显示）。
    fn unclassified_deck(&self, theme: &Theme) -> Deck {
        let default_color = theme.recall.deck_colors.first().map_or_else(|| "sun".into(), |c| c.id.clone());
        self.decks.get(None).cloned().unwrap_or_else(|| Deck {
            key: None,
            title: "未分类".into(),
            color: default_color,
            cover: None,
            parent: None,
            total: 0,
            due: 0,
            new: 0,
            remembered: 0,
            suggested: 0,
        })
    }
}

impl Overlay for Recall {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        self.open = false;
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
            return s.frame(ui, &study::Frame { theme: f.theme, win: f.win, input: f.input, dpr: f.dpr, now: f.now });
        }
        let (theme, d) = (f.theme, f.dpr);
        let shown = self.shown();
        let inside = self.inside.and_then(|k| match k {
            Some(_) => self.decks.get(k).cloned(),
            None => Some(self.unclassified_deck(theme)),
        });
        if self.inside.is_some() && inside.is_none() {
            // 当前包刚被删掉：退回首页。
            self.inside = None;
        }
        if let Some(deck) = &inside {
            let key = KeptKey { deck: deck.key, sort: self.sort, filter: self.filter, serial: self.serial, minute: f.unix / 60 };
            if self.kept.as_ref().is_none_or(|(k, _)| *k != key) {
                let keep = self.filter;
                let cards = self.want(deck.key, self.sort).map_or_else(Vec::new, |c| c.iter().filter(|c| keep.keeps(c, f.unix)).cloned().collect());
                self.kept = Some((key, cards));
            }
        }
        let subs = inside.as_ref().and_then(|k| k.key).map_or_else(Vec::new, |k| self.subs(k));
        let sub_widths = grid::sub_widths(ui, theme, &mut self.measure, &subs, d);
        let mine: &[Card] = self.kept.as_ref().filter(|_| inside.is_some()).map_or(&[], |(_, c)| c.as_slice());
        let p = place::places(theme, f.area, d, shown.len(), &sub_widths);
        let page = theme.ui_style("recall", &[]);
        let menu_open = self.plus_menu.as_ref().is_some_and(PopMenu::is_open) || self.ctx_menu.as_ref().is_some_and(PopMenu::is_open);
        let modal_open = self.prompt.is_some() || self.picker.is_some() || self.mover.is_some();

        // 先收掉点击菜单外的按下。
        if f.input.pressed
            && let Some(q) = f.pointer
        {
            if let Some(m) = self.plus_menu.as_mut() {
                m.eat(q);
            }
            if let Some(m) = self.ctx_menu.as_mut() {
                m.eat(q);
            }
        }

        let mut busy = false;
        let mut open_card_ctx = None;
        let mut open_deck_ctx = None;

        if let Some(deck) = &inside {
            (self.drag_card, self.drag_deck) = (None, None);
            let view = grid::View { deck, subs: &subs, cards: mine, now: f.unix, input: f.input, pointer: (!menu_open && !modal_open).then_some(f.pointer).flatten() };
            let drawn = grid::draw(ui, theme, &mut self.measure, &view, &p, d);
            (self.more_rect, self.plus_rect) = (drawn.more, drawn.plus);
            if let Some(k) = drawn.right_sub.and_then(|i| subs.get(i))
                && let Some(pt) = f.pointer
            {
                open_deck_ctx = Some(([pt[0], pt[1], pt[0], pt[1]], k.clone()));
            }
            if let Some((r, idx)) = drawn.right_card
                && let Some(c) = mine.get(idx)
            {
                open_card_ctx = Some((r, c.clone()));
            }
        } else {
            self.plus_rect = p.plus;
            let mut out = Vec::new();
            paint::text(&mut out, theme, [p.title[0], (p.title[1] + p.title[3] - page.title.line(d)) / 2.0], p.title[2] - p.title[0], "闪卡", &page.title, d, Align::Start);
            ui.prims(out);
            ui.icon_button_as(id("plus"), p.plus, Icon::Plus, "recall_plus", Flags::default());

            // 正在拖拽右侧闪卡时先推进拖拽态，让左侧文件夹在当前帧即可响应拖入高亮。
            let active_ptr = (!menu_open && !modal_open).then_some(f.pointer).flatten();
            if let Some(dc) = self.drag_card.as_mut() {
                if f.input.down
                    && let Some(pt) = active_ptr
                    && pulled(dc.start, pt, d)
                {
                    dc.dragging = true;
                }
            }
            let dragging_card = self.drag_card.as_ref().is_some_and(|dc| dc.dragging);
            if let Some(dd) = self.drag_deck.as_mut()
                && f.input.down
                && let Some(pt) = active_ptr
                && pulled(dd.start, pt, d)
            {
                dd.dragging = true;
            }
            // 拖着的文件夹能放进哪几包，和命令问同一条规则。
            let moving = self.drag_deck.as_ref().filter(|dd| dd.dragging).and_then(|dd| dd.deck.key);
            let rules = moving.map(|m| (m, kb_domain::deck::Decks::read(f.snap)));
            if (dragging_card || moving.is_some()) && f.input.down {
                ui.cursor_hold(Cursor::Grabbing);
            }
            let drag_from_deck = self.drag_card.as_ref().map(|dc| dc.from_deck);

            // 左栏文件夹（仅真实卡包，不含未分类）：悬停预览对应卡包，单击进卡包，右键改名/换封面/换色/删除。
            let over_folders = active_ptr.filter(|q| ui.top(*q) == COVER && contains(p.folder_area, *q));
            let spec = theme.transition("hover");
            let mut hovered: Option<Id> = None;
            let mut drop_target: Option<Id> = None;
            let (lift_m, drag_deck) = (&mut self.lift, &mut self.drag_deck);
            ui.scroll(id("folders_scroll"), p.folder_area, p.folder_content, |ui, top| {
                let mut out = Vec::new();
                if shown.is_empty() {
                    let s = theme.ui_style("recall_side", &[]);
                    paint::text(
                        &mut out,
                        theme,
                        [p.title[0], p.folder_area[1] + 24.0 * d],
                        (p.folder_area[2] - p.title[0]).max(120.0 * d),
                        "还没有卡包，点右上 ＋ 新建卡包后，可把右侧未分类闪卡拖进来",
                        &s.minor,
                        d,
                        Align::Start,
                    );
                }
                for (i, (k, base)) in shown.iter().zip(&p.folders).enumerate() {
                    let r = [base[0], base[1] - top, base[2], base[3] - top];
                    let on = over_folders.is_some_and(|q| contains(r, q));
                    if on && let Some(did) = k.key {
                        hovered = Some(did);
                        let takes_card = dragging_card && drag_from_deck != Some(Some(did));
                        let takes_deck = rules.as_ref().is_some_and(|(m, r)| mover::movable(r, *m, Some(did)));
                        if takes_card || takes_deck {
                            drop_target = Some(did);
                        }
                        if f.input.pressed
                            && drag_deck.is_none()
                            && let Some(pt) = over_folders
                        {
                            *drag_deck = Some(DragDeck { deck: k.clone(), start: pt, grab: [pt[0] - r[0], pt[1] - r[1]], size: [r[2] - r[0], r[3] - r[1]], dragging: false });
                        }
                    }
                    // 文件夹的浮起由下面的 lift 轨道管（拖卡进来时也要抬）。
                    ui.hit(id("folder").child(i), r, "recall_folder", Flags::default(), Cursor::Hand);
                    if !dragging_card && moving.is_none() && f.input.context && on && k.key.is_some() {
                        let pt = over_folders.unwrap_or([r[0], r[1]]);
                        open_deck_ctx = Some(([pt[0], pt[1], pt[0], pt[1]], k.clone()));
                    }
                    let key = id("lift").child(i).0;
                    let is_drop = drop_target.is_some() && drop_target == k.key;
                    let lift = lift_m.drive(key, if on || is_drop { 1.0 } else { 0.0 }, spec, f.now);
                    folder::draw(&mut out, theme, k, r, lift, is_drop, d);
                }
                ui.prims(out);
            });
            self.hover = hovered.map(Some);

            // 鼠标松手：完成卡片拖入卡包。
            if !f.input.down
                && let Some(dc) = self.drag_card.take()
                && dc.dragging
            {
                self.suppress_click = true;
                if let Some(did) = drop_target {
                    self.send(Request::Act("deck_move", json!({ "cards": [dc.card.node], "deck": did })));
                }
            }

            // 鼠标松手：拖着的文件夹放进指着的那一包。
            if !f.input.down
                && let Some(dd) = self.drag_deck.take()
                && dd.dragging
            {
                self.suppress_click = true;
                if let (Some(from), Some(to)) = (dd.deck.key, drop_target) {
                    self.send(Request::Act("deck_move", json!({ "move_deck": from, "deck": to })));
                }
            }

            // 右栏预览切换逻辑：拖拽过程中冻结右栏来源；平时默认展示「未分类」，移到左侧卡包时切到该卡包，移回空白处平滑退回「未分类」。
            if self.drag_card.is_none() && moving.is_none() {
                if let Some(did) = hovered {
                    self.preview = Some(did);
                    self.leave_at = None;
                } else if active_ptr.is_some_and(|q| contains(p.side, q)) {
                    self.leave_at = None;
                } else if self.preview.is_some() {
                    let blank_click = f.input.pressed && over_folders.is_some();
                    let since = *self.leave_at.get_or_insert(f.now);
                    if blank_click || f.now - since >= LEAVE_GRACE_SECS {
                        self.preview = None;
                        self.leave_at = None;
                    } else {
                        busy = true;
                    }
                }
            }
            if let Some(did) = self.preview
                && !shown.iter().any(|d| d.key == Some(did))
            {
                self.preview = None;
            }

            let deck = match self.preview {
                Some(did) => shown.iter().find(|d| d.key == Some(did)).cloned().unwrap_or_else(|| self.unclassified_deck(theme)),
                None => self.unclassified_deck(theme),
            };
            self.want(deck.key, 0);
            let all_cards = self.cards.get(&(deck.key, 0)).map_or(&[][..], Vec::as_slice);
            let filtered_cards: Vec<Card> = if deck.key.is_none() {
                all_cards.iter().filter(|c| self.time_range.keeps(c.created_ts(), f.unix)).cloned().collect()
            } else {
                all_cards.to_vec()
            };

            // 右栏头行（未分类在下方展示时间筛选条；卡包预览在右侧展示「← 未分类」快速返回钮）。
            let side_style = theme.ui_style("recall_side", &[]);
            let band = side_style.band * d;
            let extra_top = if deck.key.is_none() { 34.0 * d } else { 0.0 };
            let (spots, _) = floats::layout(theme, &deck, &filtered_cards, p.side, extra_top, d);

            let mut head_out = Vec::new();
            floats::draw_head(&mut head_out, theme, &deck, p.side, d);

            let back_btn_w = if deck.key.is_some() { 82.0 * d } else { 0.0 };
            let head_hit = [spots.head[0], spots.head[1], (spots.head[2] - back_btn_w).max(spots.head[0]), spots.head[3]];
            ui.button_as(id("float_head"), head_hit, None, "", "hit_row", Flags::default());
            ui.prims(head_out);
            if deck.key.is_some() {
                let bh = 24.0 * d;
                let by = spots.head[1] + (band - bh) / 2.0;
                let br = [spots.head[2] - back_btn_w + 6.0 * d, by, spots.head[2], by + bh];
                ui.button_as(id("float_unclassified"), br, None, "未分类", "recall_filter", Flags::default());
            }

            // 未分类闪卡顶部时间筛选条：全部 / 今天 / 近7天 / 近30天。
            if deck.key.is_none() {
                let chip_h = 26.0 * d;
                let chip_y = p.side[1] + band + 2.0 * d;
                let mut cx = p.side[0];
                let chip_style = theme.ui_style("recall_filter", &[]);
                for (i, (tr, label)) in TIME_RANGES.iter().enumerate() {
                    let tw = paint::width(&mut self.measure, theme, label, &chip_style.body) * d;
                    let cw = tw + chip_style.padding * d * 2.0;
                    let cr = [cx, chip_y, cx + cw, chip_y + chip_h];
                    ui.button_as(id("time_range").child(i), cr, None, label, "recall_filter", Flags { selected: *tr == self.time_range, ..Flags::default() });
                    cx += cw + 6.0 * d;
                }
            }

            // 右栏卡片点按 / 右键 / 按下起拖。
            let over_side = active_ptr.filter(|q| ui.top(*q) == COVER && contains(p.side, *q));
            let mut hot = Vec::with_capacity(spots.cards.len());
            for (i, &(r, nid)) in spots.cards.iter().enumerate() {
                hot.push(ui.hit(id("float_card").child(i), r, "recall_float", Flags::default(), Cursor::Arrow));
                if let Some(pt) = over_side
                    && contains(r, pt)
                {
                    if f.input.pressed && self.drag_card.is_none()
                        && let Some(card) = filtered_cards.get(i)
                    {
                        self.drag_card = Some(DragCard {
                            card: card.clone(),
                            color: deck.color.clone(),
                            from_deck: deck.key,
                            start: pt,
                            grab: [pt[0] - r[0], pt[1] - r[1]],
                            size: [r[2] - r[0], r[3] - r[1]],
                            dragging: false,
                        });
                    } else if f.input.context
                        && let Some(card) = filtered_cards.get(i)
                    {
                        open_card_ctx = Some(([pt[0], pt[1], pt[0], pt[1]], card.clone()));
                    }
                }
                let _ = nid;
            }
            self.float_deck = Some(deck.key);
            self.float_nodes = spots.cards.into_iter().map(|(_, nid)| nid).collect();

            // 切换卡包 / 时间档的平缓过渡动效：旧卡原地淡出，新卡从右侧平缓滑入并淡入。
            let next_key = (deck.key, if deck.key.is_none() { self.time_range } else { TimeRange::All });
            if next_key != self.shown_key {
                self.fade_out_prims = std::mem::take(&mut self.last_float_prims);
                self.switch_start = f.now;
                self.shown_key = next_key;
            }

            let dragging_node = self.drag_card.as_ref().filter(|dc| dc.dragging).map(|dc| dc.card.node);
            let mut cur_prims = Vec::new();
            floats::draw_cards(&mut cur_prims, theme, &deck, &filtered_cards, p.side, extra_top, dragging_node, &hot, f.unix, d);
            if dragging_node.is_none() {
                self.last_float_prims = cur_prims.clone();
            }

            let mut anim_out = Vec::new();
            let t = ((f.now - self.switch_start) / SWITCH_SECS).clamp(0.0, 1.0) as f32;
            if t < 1.0 && (!self.fade_out_prims.is_empty() || !cur_prims.is_empty()) {
                let ease = 1.0 - (1.0 - t).powi(3);
                let clip_rect = [p.side[0] - 24.0 * d, p.side[1] + band, f.area[2] + 48.0 * d, p.side[3]];
                // 旧卡原地淡出消失
                floats::push_layer(&self.fade_out_prims, clip_rect, 0.0, 1.0 - ease, &mut anim_out);
                // 新卡从右侧平缓出现（右移量由 44px 柔和收敛到 0，同步淡入）
                let dx = (1.0 - ease) * 44.0 * d;
                floats::push_layer(&cur_prims, clip_rect, dx, ease, &mut anim_out);
                busy = true;
            } else {
                self.fade_out_prims.clear();
                anim_out = cur_prims;
            }
            ui.prims(anim_out);

            // 正在拖拽闪卡时：在最上层画随鼠标移动的浮卡幽灵。
            if let Some(dc) = self.drag_card.as_ref().filter(|dc| dc.dragging)
                && let Some(pt) = f.pointer
            {
                let x0 = pt[0] - dc.grab[0];
                let y0 = pt[1] - dc.grab[1];
                let r = [x0, y0, x0 + dc.size[0], y0 + dc.size[1]];
                let center = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
                let f_style = paint::style(theme, &["recall_float"], Some(&dc.color));
                let mut ghost = Vec::new();
                floats::draw_one(&mut ghost, theme, &f_style, &dc.color, &dc.card, r, center, -0.04, f.unix, d);
                ui.prims(ghost);
            }

            // 拖着的文件夹跟着指针走，缩小、半透明，好看清底下指着哪一包。
            if let Some(dd) = self.drag_deck.as_ref().filter(|dd| dd.dragging)
                && let Some(pt) = f.pointer
            {
                let ghost = theme.ui_style("recall_deck_ghost", &[]);
                let k = ghost.scale;
                let at = [pt[0] - dd.grab[0] * k, pt[1] - dd.grab[1] * k];
                // 画在原点、整组缩放挪过去；clip 按变换前的坐标，四边放出一圈给影子。
                let [w, h] = dd.size;
                let mut out = vec![Prim::Layer { clip: [-w, -h, w * 2.0, h * 2.0], alpha: ghost.opacity, transform: [k, 0.0, 0.0, k, at[0], at[1]] }];
                folder::draw(&mut out, theme, &dd.deck, [0.0, 0.0, w, h], 0.0, false, d);
                out.push(Prim::Unlayer);
                ui.prims(out);
            }

            busy |= self.lift.sweep();
        }

        if let Some((r, c)) = open_card_ctx {
            let pt = f.pointer.unwrap_or([r[0], r[1]]);
            self.open_card_menu([pt[0], pt[1], pt[0], pt[1]], &c);
        }
        if let Some((r, deck)) = open_deck_ctx {
            let cols = Self::deck_cols(theme, f.snap, &deck);
            self.open_ctx(r, cols);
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
            pr.frame(ui, theme, f.win, f.input, f.pointer, d);
        }
        if let Some(pk) = self.picker.as_mut() {
            busy |= pk.frame(ui, theme, f.snap, f.win, f.input, f.pointer, d);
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
                    Some(did) => self.send(Request::Act("flashcard", json!({ "nodes": [nid], "on": true, "deck": did }))),
                    None => {
                        self.send(Request::Act("flashcard", json!({ "nodes": [nid], "on": true })));
                        self.send(Request::Act("deck_move", json!({ "cards": [nid] })));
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
            if let Some(args) = picked {
                self.send(Request::Act("deck_move", args));
            }
            return;
        }
        if let Some(m) = self.plus_menu.as_mut()
            && let Some((act, ())) = m.handle(events)
        {
            match act {
                PlusAct::Card(target) => self.create_card(target),
                PlusAct::Pick(target) => {
                    let title = self.decks.get(target).map_or_else(|| "未分类".into(), |d| d.title.clone());
                    self.picker = Some(Picker::open(target, title));
                }
                PlusAct::Deck => self.prompt = Some(Prompt::create_deck()),
                PlusAct::SubDeck(parent) => self.prompt = Some(Prompt::create_sub_deck(parent)),
            }
            return;
        }
        if let Some(m) = self.ctx_menu.as_mut()
            && let Some((act, ())) = m.handle(events)
        {
            match act {
                CtxAct::RenameDeck(did) => {
                    let cur = self.decks.get(Some(did)).map(|d| d.title.clone()).unwrap_or_default();
                    self.prompt = Some(Prompt::rename_deck(did, cur));
                }
                CtxAct::SetCover(did) => {
                    let mut pick = Pick::default();
                    pick.start(|d| d.add_filter("图片", kb_domain::media::IMAGES).pick_file());
                    self.cover_pick = Some((did, pick));
                }
                CtxAct::MoveDeck(did) => self.ask_move(Moving::Deck(did)),
                CtxAct::Show(filter) => self.filter = filter,
                CtxAct::Sort(sort) => self.sort = sort,
                CtxAct::ClearCover(did) => {
                    self.send(Request::Act("set_property", json!({ "node": did, "key": "cover" })));
                }
                CtxAct::ColorDeck(did, idx) => {
                    if let Some(c) = f.theme.recall.deck_colors.get(idx) {
                        self.send(Request::Act("deck_edit", json!({ "deck": did, "color": c.id })));
                    }
                }
                CtxAct::DeleteDeck(did) => {
                    if self.inside == Some(Some(did)) {
                        self.go_up();
                    }
                    if self.preview == Some(did) {
                        self.preview = None;
                    }
                    self.send(Request::Act("deck_delete", json!({ "deck": did })));
                }
                CtxAct::EditCard(nid) => self.effects.push(Effect::Open(nid, Origin::Note)),
                CtxAct::MoveCard(nid, from) => self.ask_move(Moving::Card(nid, from)),
                CtxAct::UnmarkCard(nid) => self.send(Request::Act("flashcard", json!({ "nodes": [nid], "on": false }))),
            }
            return;
        }

        let shown = self.shown();
        let grid_len = self.kept.as_ref().map_or(0, |(_, c)| c.len());
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("plus") => self.open_plus(vec![
                    Row { act: PlusAct::Card(None), icon: Some(Icon::Cards), label: "新建卡片".into(), selected: false },
                    Row { act: PlusAct::Deck, icon: Some(Icon::Book), label: "新建卡包".into(), selected: false },
                ]),
                Event::Clicked(i) if i == id("deck_add") => {
                    if let Some(k) = self.inside {
                        let mut rows = vec![
                            Row { act: PlusAct::Card(k), icon: Some(Icon::Cards), label: "新建卡片".into(), selected: false },
                            Row { act: PlusAct::Pick(k), icon: Some(Icon::Pick), label: "从笔记选卡".into(), selected: false },
                        ];
                        // 「未分类」不是卡包，下面建不了子卡包。
                        if let Some(parent) = k {
                            rows.push(Row { act: PlusAct::SubDeck(parent), icon: Some(Icon::Book), label: "新建子卡包".into(), selected: false });
                        }
                        self.open_plus(rows);
                    }
                }
                Event::Clicked(i) if i == id("start") => {
                    if let Some(k) = self.inside {
                        self.study(Some(k));
                    }
                }
                Event::Clicked(i) if i == id("deck_more") => {
                    // 「未分类」没有卡包操作，只有筛选、排序两列。
                    let mut cols = self.inside.flatten().and_then(|k| self.decks.get(Some(k))).map_or_else(Vec::new, |deck| Self::deck_cols(f.theme, f.snap, deck));
                    cols.extend(self.view_cols());
                    self.open_ctx(self.more_rect, cols);
                }
                Event::Clicked(i) if i == id("deck_rename") => {
                    if let Some(Some(did)) = self.inside {
                        let cur = self.decks.get(Some(did)).map(|d| d.title.clone()).unwrap_or_default();
                        self.prompt = Some(Prompt::rename_deck(did, cur));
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
                    if let Some(n) = (0..shown.len()).find(|&n| i == id("folder").child(n)) {
                        if !self.suppress_click {
                            self.enter(shown[n].key);
                        }
                    } else if let Some(n) = (0..subs.len()).find(|&n| i == id("sub").child(n)) {
                        self.enter(subs[n].key);
                    } else if let Some(n) = (0..TIME_RANGES.len()).find(|&n| i == id("time_range").child(n)) {
                        self.time_range = TIME_RANGES[n].0;
                    } else if !self.suppress_click
                        && let Some(n) = (0..self.float_nodes.len()).find(|&n| i == id("float_card").child(n))
                    {
                        self.effects.push(Effect::Open(self.float_nodes[n], Origin::Note));
                    } else if let Some(n) = (0..grid_len).find(|&n| i == id("grid_card").child(n))
                        && let Some(c) = self.kept.as_ref().and_then(|(_, cs)| cs.get(n))
                    {
                        self.effects.push(Effect::Open(c.node, Origin::Note));
                    }
                }
                _ => {}
            }
        }
    }

    /// 复习页和弹窗的输入框（egui 的字画在 kb-ui 上面）。
    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        if let Some(s) = self.session.as_mut() {
            s.fields(ctx, f.theme, f.dpr, self.now);
            s.keys(ctx, self.now);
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
        self.effects.drain(..).chain(session.into_iter().map(Effect::Send)).collect()
    }

    /// 命令线程回来的只读 / 写入回答（按代际标签过滤旧会话 / 旧版本过期回包）。
    fn reply(&mut self, name: &str, v: &Value, tag: u64) {
        match name {
            "review_queue" | "card" | "review" => {
                if let Some(s) = self.session.as_mut() {
                    s.reply(name, v, tag);
                }
            }
            "decks" if tag == self.decks_tag => self.decks = Decks::read(v),
            "deck_cards" => {
                if let Some(at) = self.waiting.remove(&tag) {
                    self.cards.insert(at, data::cards(v));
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

    /// Esc：依次收弹窗、收菜单、离开复习页、从卡包退回首页。
    fn back(&mut self) -> bool {
        if self.prompt.take().is_some() || self.picker.take().is_some() || self.mover.take().is_some() {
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
                PromptKind::CreateDeck => self.send(Request::Act("deck_create", json!({ "title": title }))),
                PromptKind::CreateSubDeck(parent) => self.send(Request::Act("deck_create", json!({ "title": title, "parent": parent }))),
                PromptKind::RenameDeck(did) => self.send(Request::Act("deck_edit", json!({ "deck": did, "title": title }))),
            }
        }
    }
}
