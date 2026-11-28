//! 闪卡首页（restyle-v3.md P12b，ui-redesign.md「闪卡规矩」）：盖住白板露出来的那块（和编辑页一样在白板页面里，聊天面板留着）。
//! 首页：顶上今天（到期总数、分段条、开始），左栏卡包画成文件夹，右栏浮着当前那一包的卡（悬停换包）；点文件夹 = 开始复习这一包
//! （没到期就打开它），封面左上小圆钮 = 进卡包；卡包里是网格 + 筛选 / 排序。
//! 数据只经命令拿（`decks`、`deck_cards`，ops.rs 的 Read），快照换了版本才重取。`Recall::study` 打开复习页（study.rs，P12c），
//! 它开着时整窗是复习（沉浸），返回 / 完成回到进来的那页。
//! 摆放在 place.rs（唯一的函数），文件夹、今天、浮卡、网格各一个文件画。

mod data;
mod floats;
mod folder;
mod grid;
mod place;
mod study;
mod study_card;
mod study_data;
mod study_end;
mod study_place;
mod today;

use std::collections::{HashMap, VecDeque};

use kb_motion::Motion;
use kb_scene::draw::{Align, Rect};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui};
use serde_json::{Value, json};

pub use data::{Card, Deck, DeckKey, Decks};
use grid::{FILTERS, Filter, SORTS};
pub use study::{Grade, Reveal, Study};
pub use study_data::{Ask, Face, Kind, rich};

use crate::{
    layers::COVER,
    measure::Measure,
    ops::Request,
    overlays::{Effect, Overlay, PageIn},
    paint,
    pop_menu::{PopMenu, Row, column},
};

/// 右上 ＋ 钮弹出的新建菜单。
#[derive(Clone, Copy)]
enum PlusAct {
    Card,
    Deck,
}

/// 闪卡页里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("recall").part(name)
}

/// 复习页的输入框和键盘（egui 那一趟）：作答、填空的框，空格、1 / 2 / 3、← / →。
fn study_input(ctx: &egui::Context, r: &mut Recall, theme: &Theme, dpr: f32) {
    if let Some(s) = r.session.as_mut() {
        s.fields(ctx, theme, dpr, r.now);
        s.keys(ctx, r.now);
    }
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
    /// ＋ 钮的矩形和弹出的新建菜单。
    plus_rect: Rect,
    plus_menu: Option<PopMenu<PlusAct, ()>>,
    /// 开着的复习页（沉浸，整窗）；None = 首页或卡包页。
    pub session: Option<Study>,
    /// 揭开答案的方式（设置 `[recall] reveal`，外壳在设置读到 / 改了时写进来）。
    pub reveal: Reveal,
    /// 上一帧的动画时钟：点击、键盘在帧外处理时用它当"现在"。
    now: f64,
    hover: Option<DeckKey>,
    lift: Motion<f32>,
    measure: Measure,
    /// 要发的请求、发出还没回来的 `deck_cards`（回复按发出的顺序到，命令线程只有一条）。
    asks: Vec<Request>,
    waiting: VecDeque<(DeckKey, usize)>,
    rev: Option<u64>,
    /// 卡包页上筛过的卡：（包、排序、筛选、数据换了几次、分钟）不变就不重筛重复制（两千张的卡包每帧几千次分配）。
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

    /// 开始复习：deck = None 是全部到期，Some(包) 是这一包（含子卡包）。复习页取 `review_queue { deck }`，返回时回到现在这页（首页或卡包页）。
    pub fn study(&mut self, deck: Option<DeckKey>) {
        let named = deck.and_then(|k| self.decks.get(k));
        let mut path = vec!["闪卡".to_string()];
        if let Some(parent) = named.and_then(|d| d.parent).and_then(|p| self.decks.get(Some(p))) {
            path.push(parent.title.clone());
        }
        path.push(named.map_or_else(|| "今天".to_string(), |d| d.title.clone()));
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
        self.filter = Filter::All;
    }

    /// 截图用：直接装上数据（没有知识库时命令发不出去）。
    pub fn fill(&mut self, decks: Decks, cards: HashMap<(DeckKey, usize), Vec<Card>>, rev: u64) {
        (self.decks, self.cards, self.rev) = (decks, cards, Some(rev));
        self.serial += 1;
    }

    /// 要这一包这一档排序的卡（还没有、也没在等就发 `deck_cards`）。
    fn want(&mut self, key: DeckKey, sort: usize) -> Option<&Vec<Card>> {
        let at = (key, sort);
        if !self.cards.contains_key(&at) && !self.waiting.contains(&at) {
            self.waiting.push_back(at);
            self.asks.push(Request::Read("deck_cards", json!({ "deck": key, "sort": SORTS[sort].0 })));
        }
        self.cards.get(&at)
    }

    /// 快照换了版本：数全部重取。
    fn sync(&mut self, rev: u64) {
        if self.rev != Some(rev) {
            self.rev = Some(rev);
            self.cards.clear();
            self.serial += 1;
            self.asks.push(Request::Read("decks", json!({})));
        }
    }

    /// 首页上看得见的文件夹：顶层卡包和收集盒。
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
        if let Some(deck) = &inside {
            let key = KeptKey { deck: deck.key, sort: self.sort, filter: self.filter, serial: self.serial, minute: f.unix / 60 };
            if self.kept.as_ref().is_none_or(|(k, _)| *k != key) {
                let keep = self.filter;
                let cards = self.want(deck.key, self.sort).map_or_else(Vec::new, |c| c.iter().filter(|c| keep.keeps(c, f.unix)).cloned().collect());
                // 答案还没回来时存的是空的；回来时 serial 变了，下一帧重筛。
                self.kept = Some((key, cards));
            }
        }
        let mine: &[Card] = self.kept.as_ref().filter(|_| inside.is_some()).map_or(&[], |(_, c)| c.as_slice());
        let p = place::places(theme, f.area, d, shown.len());
        // 页底挡住下面的白板，指针也归这一层。
        let page = theme.ui_style("recall", &[]);
        self.plus_rect = p.plus;
        ui.icon_button_as(id("plus"), p.plus, Icon::Plus, "recall_plus", Flags::default());
        if let Some(m) = self.plus_menu.as_mut() {
            if f.input.pressed
                && let Some(q) = f.pointer
            {
                m.eat(q);
            }
            m.frame(ui, theme, d, f.area);
        }
        if let Some(deck) = &inside {
            let view = grid::View { deck, cards: mine, filter: self.filter, sort: self.sort, now: f.unix };
            grid::draw(ui, theme, &mut self.measure, &view, &p, d);
            return false;
        }
        let mut out = Vec::new();
        paint::text(&mut out, theme, [p.title[0], (p.title[1] + p.title[3] - page.title.line(d)) / 2.0], p.title[2] - p.title[0], "闪卡", &page.title, d, Align::Start);
        ui.prims(out);
        today::draw(ui, theme, &mut self.measure, &self.decks, &p, d);
        // 文件夹：先摆看不见的点按块（文件夹压在它上面画），悬停自己按指针算（命中表归这一层才算）。
        let over = f.pointer.filter(|q| ui.top(*q) == COVER);
        self.hover = shown.iter().zip(&p.folders).find(|(_, r)| over.is_some_and(|q| q[0] >= r[0] && q[0] <= r[2] && q[1] >= r[1] && q[1] <= r[3])).map(|(k, _)| k.key);
        let spec = theme.transition("hover");
        let mut out = Vec::new();
        let mut fronts = Vec::new();
        for (i, (k, r)) in shown.iter().zip(&p.folders).enumerate() {
            ui.button_as(id("folder").child(i), *r, None, "", "recall_hit", Flags::default());
            let key = id("lift").child(i).0;
            let lift = self.lift.drive(key, if self.hover == Some(k.key) { 1.0 } else { 0.0 }, spec, f.now);
            folder::draw(&mut out, theme, &mut self.measure, k, *r, lift, d);
            fronts.push(folder::front(theme, *r, lift, d));
        }
        ui.prims(out);
        // 封面左上的小圆钮：进卡包。
        let enter = theme.ui_style("recall_enter", &[]);
        let (ew, m) = (enter.size[0] * d, enter.padding * d);
        for (i, fr) in fronts.iter().enumerate() {
            ui.icon_button_as(id("enter").child(i), [fr[0] + m, fr[1] + m, fr[0] + m + ew, fr[1] + m + ew], Icon::Cards, "recall_enter", Flags::default());
        }
        // 右栏：悬停的那包，没悬停就是到期最多的。
        let float = self.hover.and_then(|k| shown.iter().find(|d| d.key == k)).or_else(|| shown.iter().max_by_key(|d| d.due)).cloned();
        if let Some(deck) = float {
            self.want(deck.key, 0);
            let cards = self.cards.get(&(deck.key, 0)).map_or(&[][..], Vec::as_slice);
            let mut out = Vec::new();
            floats::draw(&mut out, theme, &mut self.measure, &deck, cards, p.side, f.unix, d);
            ui.prims(out);
        }
        self.lift.sweep()
    }

    /// 这一帧的点击：开始、文件夹、进卡包、返回、筛选、排序。
    fn handle(&mut self, events: &[Event], _: &PageIn) {
        if let Some(s) = self.session.as_mut() {
            s.handle(events, self.now);
            if s.leave {
                self.leave_study();
            }
            return;
        }
        if let Some(m) = self.plus_menu.as_mut()
            && let Some((act, ())) = m.handle(events)
        {
            match act {
                PlusAct::Card => {
                    let mut props = String::from("flashcard: true");
                    if let Some(Some(deck)) = self.inside {
                        props.push_str(&format!("\ndeck: {deck}"));
                    }
                    self.asks.push(Request::Act("create", json!({ "title": "新闪卡", "props": props })));
                }
                PlusAct::Deck => {
                    let mut args = json!({ "title": "新卡包" });
                    if let Some(Some(parent)) = self.inside {
                        args["parent"] = json!(parent);
                    }
                    self.asks.push(Request::Act("deck_create", args));
                }
            }
            return;
        }
        let shown = self.shown();
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("plus") => {
                    let m = self.plus_menu.get_or_insert_with(|| PopMenu::new("recall_plus_menu"));
                    let rows = vec![
                        Row { act: PlusAct::Card, icon: Some(Icon::Cards), label: "新建闪卡".into(), selected: false },
                        Row { act: PlusAct::Deck, icon: Some(Icon::Book), label: "新建卡包".into(), selected: false },
                    ];
                    m.open(self.plus_rect, column(rows), None, ());
                }
                Event::Clicked(i) if i == id("start") => self.study(self.inside),
                Event::Clicked(i) if i == id("back") => self.inside = None,
                Event::Picked(i, n) if i == id("sort") => self.sort = n.min(SORTS.len() - 1),
                Event::Clicked(i) => {
                    let hit = |name: &str| (0..shown.len().max(FILTERS.len())).find(|n| i == id(name).child(*n));
                    if let Some(n) = hit("folder").filter(|n| *n < shown.len()) {
                        let k = &shown[n];
                        if k.due > 0 { self.study(Some(k.key)) } else { self.enter(k.key) }
                    } else if let Some(n) = hit("enter").filter(|n| *n < shown.len()) {
                        self.enter(shown[n].key);
                    } else if let Some(n) = hit("filter").filter(|n| *n < FILTERS.len()) {
                        self.filter = FILTERS[n].0;
                    }
                }
                _ => {}
            }
        }
    }

    /// 复习页的输入（egui 的字画在 kb-ui 上面）。
    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        study_input(ctx, self, f.theme, f.dpr);
    }

    fn take(&mut self) -> Vec<Effect> {
        let session = self.session.as_mut().map(Study::take_requests).unwrap_or_default();
        self.asks.drain(..).chain(session).map(Effect::Send).collect()
    }

    /// 命令线程回来的只读回答。
    fn reply(&mut self, name: &str, v: &Value) {
        match name {
            "review_queue" | "card" | "review" => {
                if let Some(s) = self.session.as_mut() {
                    s.reply(name, v);
                }
            }
            "decks" => self.decks = Decks::read(v),
            "deck_cards" => {
                if let Some(at) = self.waiting.pop_front() {
                    self.cards.insert(at, data::cards(v));
                    self.serial += 1;
                }
            }
            _ => {}
        }
    }

    /// 复习页开着：回到进来的那页；否则从卡包退回首页。
    fn back(&mut self) {
        if self.studying() {
            self.leave_study();
        } else {
            self.inside = None;
        }
    }
}
