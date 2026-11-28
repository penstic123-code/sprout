//! 闪卡页（restyle-v3.md P12b，ui-redesign.md「闪卡规矩」）：盖住白板露出来的那块（聊天面板留着）。
//! 首页：左栏卡包文件夹，右栏锁定预览当前包（微歪斜卡片，点卡直接打开编辑、点标题进卡包，悬停切换但不窜回）；
//! 单击文件夹 = 进卡包，右键文件夹 = 重命名 / 换颜色 / 删除卡包；右上 ＋ 建卡包（先起名）或新建闪卡（进「未分类」并打开编辑）。
//! 卡包里：点「开始复习」复习本包待学（到期 + 新卡），点「新建闪卡」建入本包并打开编辑，点「从笔记选卡」挑选白板已有卡片加入本包；
//! 网格里的卡片可左键打开编辑、右键移动卡包或取消闪卡。

mod data;
mod dialogs;
mod floats;
mod folder;
mod grid;
mod place;
mod study;
mod study_card;
mod study_data;
mod study_end;
mod study_place;

use std::collections::HashMap;

use kb_domain::Id;
use kb_motion::Motion;
use kb_scene::draw::{Align, Rect};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, geom::contains};
use serde_json::{Value, json};

pub use data::{Card, Deck, DeckKey, Decks};
use dialogs::{Picker, Prompt, PromptKind};
use grid::{FILTERS, Filter, SORTS};
pub use study::{Grade, Reveal, Study};
pub use study_data::{Ask, Face, Kind, rich};

use crate::{
    layers::COVER,
    measure::Measure,
    ops::{next_tag, Request},
    overlays::{Effect, Overlay, PageIn},
    page_view::Origin,
    paint,
    pop_menu::{Col, PopMenu, Row, column},
};

/// 首页右上 ＋ 钮弹出的新建菜单。
#[derive(Clone, Copy)]
enum PlusAct {
    Card,
    Deck,
}

/// 卡包或卡片右键菜单的动作。
#[derive(Clone, Copy)]
enum CtxAct {
    RenameDeck(Id),
    ColorDeck(Id, usize),
    DeleteDeck(Id),
    EditCard(Id),
    MoveCard(Id, DeckKey),
    UnmarkCard(Id),
}

/// 闪卡页里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("recall").part(name)
}

/// 首页 n 个文件夹各在哪（截图按它把指针放到某一包上）。
pub fn folder_rects(theme: &Theme, area: Rect, dpr: f32, n: usize) -> Vec<Rect> {
    place::places(theme, area, dpr, n).folders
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
    /// 右侧当前锁定预览的卡包（悬停文件夹时切过去并停住，鼠标移开不窜回）。
    preview: Option<DeckKey>,
    /// 本帧右侧预览区显示的卡包和卡片节点（给点击事件取目标）。
    float_deck: Option<DeckKey>,
    float_nodes: Vec<Id>,
    /// 右上 ＋ 钮、卡包「⋯」钮的锚点，以及弹出菜单。
    plus_rect: Rect,
    more_rect: Option<Rect>,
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
        if let Some(parent) = named.and_then(|d| d.parent).and_then(|p| self.decks.get(Some(p))) {
            path.push(parent.title.clone());
        }
        path.push(named.map_or_else(|| "未分类".to_string(), |d| d.title.clone()));
        let color = named.map(|d| d.color.clone());
        self.session = Some(Study::new(deck, self.inside, path, color, self.reveal));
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
        self.preview = Some(key);
        self.filter = Filter::All;
        self.close_popups();
    }

    /// 截图用：直接装上数据（没有知识库时命令发不出去）。
    pub fn fill(&mut self, decks: Decks, cards: HashMap<(DeckKey, usize), Vec<Card>>, rev: u64) {
        (self.decks, self.cards, self.rev) = (decks, cards, Some(rev));
        self.serial += 1;
    }

    fn send(&mut self, req: Request) {
        self.effects.push(Effect::Send(req));
    }

    fn close_popups(&mut self) {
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
            self.preview = Some(None);
        }
        self.open_created = true;
        self.send(Request::Act("create", json!({ "title": "", "props": props })));
    }

    /// 打开卡包操作菜单（重命名、删除、换颜色）。
    fn open_deck_menu(&mut self, theme: &Theme, anchor: Rect, deck: &Deck) {
        let Some(did) = deck.key else { return };
        let acts = Col {
            head: "卡包",
            rows: vec![
                Row { act: CtxAct::RenameDeck(did), icon: Some(Icon::Pen), label: "重命名".into(), selected: false },
                Row { act: CtxAct::DeleteDeck(did), icon: Some(Icon::Trash), label: "删除卡包".into(), selected: false },
            ],
        };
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
        let m = self.ctx_menu.get_or_insert_with(|| PopMenu::new("recall_ctx_menu"));
        m.open(anchor, vec![acts, colors], None, ());
    }

    /// 打开闪卡操作菜单（编辑、取消闪卡、移动到其他卡包 / 未分类）。
    fn open_card_menu(&mut self, anchor: Rect, card: &Card) {
        let acts = Col {
            head: "闪卡",
            rows: vec![
                Row { act: CtxAct::EditCard(card.node), icon: Some(Icon::Pen), label: "编辑卡片".into(), selected: false },
                Row { act: CtxAct::UnmarkCard(card.node), icon: Some(Icon::Trash), label: "取消闪卡".into(), selected: false },
            ],
        };
        let mut dests: Vec<Row<CtxAct>> = self
            .decks
            .list
            .iter()
            .filter(|d| d.key != card.deck)
            .map(|d| Row { act: CtxAct::MoveCard(card.node, d.key), icon: Some(Icon::Book), label: d.title.clone(), selected: false })
            .collect();
        if card.deck.is_some() && !dests.iter().any(|r| matches!(r.act, CtxAct::MoveCard(_, None))) {
            dests.push(Row { act: CtxAct::MoveCard(card.node, None), icon: Some(Icon::Inbox), label: "未分类".into(), selected: false });
        }
        let mut cols = vec![acts];
        if !dests.is_empty() {
            cols.push(Col { head: "移到卡包", rows: dests });
        }
        let m = self.ctx_menu.get_or_insert_with(|| PopMenu::new("recall_ctx_menu"));
        m.open(anchor, cols, None, ());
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

    /// 首页上看得见的文件夹：顶层卡包和未分类。
    fn shown(&self) -> Vec<Deck> {
        self.decks.top().cloned().collect()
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
        !self.studying() && self.prompt.is_none() && self.picker.is_none()
    }

    /// 画一帧；返回还有没有过渡在跑。
    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        self.sync(f.snap.rev);
        self.now = f.now;
        if let Some(s) = self.session.as_mut() {
            return s.frame(ui, &study::Frame { theme: f.theme, win: f.win, input: f.input, dpr: f.dpr, now: f.now });
        }
        let (theme, d) = (f.theme, f.dpr);
        let shown = self.shown();
        let inside = self.inside.and_then(|k| self.decks.get(k).cloned());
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
        let mine: &[Card] = self.kept.as_ref().filter(|_| inside.is_some()).map_or(&[], |(_, c)| c.as_slice());
        let p = place::places(theme, f.area, d, shown.len());
        let page = theme.ui_style("recall", &[]);
        let menu_open = self.plus_menu.as_ref().is_some_and(PopMenu::is_open) || self.ctx_menu.as_ref().is_some_and(PopMenu::is_open);
        let modal_open = self.prompt.is_some() || self.picker.is_some();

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
        self.more_rect = None;
        let mut open_card_ctx = None;
        let mut open_deck_ctx = None;

        if let Some(deck) = &inside {
            let view = grid::View { deck, cards: mine, filter: self.filter, sort: self.sort, now: f.unix, input: f.input, pointer: (!menu_open && !modal_open).then_some(f.pointer).flatten() };
            let drawn = grid::draw(ui, theme, &mut self.measure, &view, &p, d);
            self.more_rect = drawn.more;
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

            // 文件夹（可滚动）：先摆点按块再画文件夹；单击直接进卡包，右键开菜单（重命名 / 换色 / 删除）。
            let over = (!menu_open && !modal_open).then_some(f.pointer).flatten().filter(|q| ui.top(*q) == COVER && contains(p.folder_area, *q));
            let spec = theme.transition("hover");
            let mut hovered = None;
            let (lift_m, measure) = (&mut self.lift, &mut self.measure);
            ui.scroll(id("folders_scroll"), p.folder_area, p.folder_content, |ui, top| {
                let mut out = Vec::new();
                for (i, (k, base)) in shown.iter().zip(&p.folders).enumerate() {
                    let r = [base[0], base[1] - top, base[2], base[3] - top];
                    let on = over.is_some_and(|q| contains(r, q));
                    if on {
                        hovered = Some(k.key);
                    }
                    ui.button_as(id("folder").child(i), r, None, "", "recall_hit", Flags::default());
                    if f.input.context && on && k.key.is_some() {
                        let pt = over.unwrap_or([r[0], r[1]]);
                        open_deck_ctx = Some(([pt[0], pt[1], pt[0], pt[1]], k.clone()));
                    }
                    let key = id("lift").child(i).0;
                    let lift = lift_m.drive(key, if on { 1.0 } else { 0.0 }, spec, f.now);
                    folder::draw(&mut out, theme, measure, k, r, lift, d);
                }
                ui.prims(out);
            });
            self.hover = hovered;
            if let Some(k) = self.hover {
                self.preview = Some(k);
            }

            // 右栏预览：始终锁定在当前 preview 的包（不随鼠标移出文件夹窜回别包）。
            let locked = self.preview.and_then(|k| shown.iter().find(|d| d.key == k));
            let picked = locked.or_else(|| shown.iter().find(|d| d.total > 0)).or_else(|| shown.first()).cloned();
            if let Some(deck) = picked {
                self.preview = Some(deck.key);
                self.want(deck.key, 0);
                let cards = self.cards.get(&(deck.key, 0)).map_or(&[][..], Vec::as_slice);
                let (spots, _) = floats::layout(theme, &deck, cards, p.side, d);
                ui.button_as(id("float_head"), spots.head, None, "", "recall_hit", Flags::default());
                for (i, &(r, _)) in spots.cards.iter().enumerate() {
                    ui.button_as(id("float_card").child(i), r, None, "", "recall_hit", Flags::default());
                }
                self.float_deck = Some(deck.key);
                self.float_nodes = spots.cards.into_iter().map(|(_, nid)| nid).collect();
                let mut out = Vec::new();
                floats::draw(&mut out, theme, &mut self.measure, &deck, cards, p.side, f.unix, d);
                ui.prims(out);
            } else {
                self.float_deck = None;
                self.float_nodes.clear();
            }
            busy |= self.lift.sweep();
        }

        if let Some((r, c)) = open_card_ctx {
            let pt = f.pointer.unwrap_or([r[0], r[1]]);
            self.open_card_menu([pt[0], pt[1], pt[0], pt[1]], &c);
        }
        if let Some((r, deck)) = open_deck_ctx {
            self.open_deck_menu(theme, r, &deck);
        }

        // 所有弹出菜单与弹窗一律画在最顶层，绝不被下面的按钮或筛选条遮住。
        if let Some(m) = self.plus_menu.as_mut() {
            m.frame(ui, theme, d, f.area);
        }
        if let Some(m) = self.ctx_menu.as_mut() {
            m.frame(ui, theme, d, f.area);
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
        if let Some(m) = self.plus_menu.as_mut()
            && let Some((act, ())) = m.handle(events)
        {
            match act {
                PlusAct::Card => self.create_card(None),
                PlusAct::Deck => self.prompt = Some(Prompt::create_deck()),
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
                CtxAct::ColorDeck(did, idx) => {
                    if let Some(c) = f.theme.recall.deck_colors.get(idx) {
                        self.send(Request::Act("deck_edit", json!({ "deck": did, "color": c.id })));
                    }
                }
                CtxAct::DeleteDeck(did) => {
                    if self.inside == Some(Some(did)) {
                        self.inside = None;
                    }
                    if self.preview == Some(Some(did)) {
                        self.preview = None;
                    }
                    self.send(Request::Act("deck_delete", json!({ "deck": did })));
                }
                CtxAct::EditCard(nid) => self.effects.push(Effect::Open(nid, Origin::Note)),
                CtxAct::MoveCard(nid, to) => {
                    let args = match to {
                        Some(did) => json!({ "cards": [nid], "deck": did }),
                        None => json!({ "cards": [nid] }),
                    };
                    self.send(Request::Act("deck_move", args));
                }
                CtxAct::UnmarkCard(nid) => self.send(Request::Act("flashcard", json!({ "nodes": [nid], "on": false }))),
            }
            return;
        }

        let shown = self.shown();
        let grid_len = self.kept.as_ref().map_or(0, |(_, c)| c.len());
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("plus") => {
                    let m = self.plus_menu.get_or_insert_with(|| PopMenu::new("recall_plus_menu"));
                    let rows = vec![
                        Row { act: PlusAct::Card, icon: Some(Icon::Cards), label: "新建闪卡（进未分类）".into(), selected: false },
                        Row { act: PlusAct::Deck, icon: Some(Icon::Book), label: "新建卡包".into(), selected: false },
                    ];
                    m.open(self.plus_rect, column(rows), None, ());
                }
                Event::Clicked(i) if i == id("start") => {
                    if let Some(k) = self.inside {
                        self.study(Some(k));
                    }
                }
                Event::Clicked(i) if i == id("deck_new") => {
                    if let Some(k) = self.inside {
                        self.create_card(k);
                    }
                }
                Event::Clicked(i) if i == id("deck_pick") => {
                    if let Some(k) = self.inside {
                        let title = self.decks.get(k).map_or_else(|| "未分类".into(), |d| d.title.clone());
                        self.picker = Some(Picker::open(k, title));
                    }
                }
                Event::Clicked(i) if i == id("deck_more") => {
                    if let (Some(anchor), Some(deck)) = (self.more_rect, self.inside.and_then(|k| self.decks.get(k).cloned())) {
                        self.open_deck_menu(f.theme, anchor, &deck);
                    }
                }
                Event::Clicked(i) if i == id("deck_rename") => {
                    if let Some(Some(did)) = self.inside {
                        let cur = self.decks.get(Some(did)).map(|d| d.title.clone()).unwrap_or_default();
                        self.prompt = Some(Prompt::rename_deck(did, cur));
                    }
                }
                Event::Clicked(i) if i == id("back") => {
                    self.inside = None;
                    self.close_popups();
                }
                Event::Clicked(i) if i == id("float_head") => {
                    if let Some(k) = self.float_deck {
                        self.enter(k);
                    }
                }
                Event::Picked(i, n) if i == id("sort") => self.sort = n.min(SORTS.len() - 1),
                Event::Clicked(i) => {
                    if let Some(n) = (0..shown.len()).find(|&n| i == id("folder").child(n)) {
                        self.enter(shown[n].key);
                    } else if let Some(n) = (0..self.float_nodes.len()).find(|&n| i == id("float_card").child(n)) {
                        self.effects.push(Effect::Open(self.float_nodes[n], Origin::Note));
                    } else if let Some(n) = (0..FILTERS.len()).find(|&n| i == id("filter").child(n)) {
                        self.filter = FILTERS[n].0;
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
    fn back(&mut self) {
        if self.prompt.take().is_some() || self.picker.take().is_some() {
            return;
        }
        if self.plus_menu.as_mut().is_some_and(PopMenu::close) || self.ctx_menu.as_mut().is_some_and(PopMenu::close) {
            return;
        }
        if self.studying() {
            self.leave_study();
        } else {
            self.inside = None;
        }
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
                PromptKind::RenameDeck(did) => self.send(Request::Act("deck_edit", json!({ "deck": did, "title": title }))),
            }
        }
    }
}
