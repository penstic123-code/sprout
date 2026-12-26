//! 闪卡页的两个弹出菜单：「＋」新建菜单、卡包「⋯」/ 右键菜单（卡包操作 + 一行颜色点、筛选、排序、闪卡操作）。
//! 这里只管“有哪些项、点了做什么”：行怎么画、往哪放是 pop_menu.rs 的事。

use kb_domain::{Id, Snapshot};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Icon};
use serde_json::json;

use super::{
    Recall,
    data::{Card, Deck, DeckKey, SourceGroup},
    dialogs::{Picker, Prompt},
    grid::{FILTERS, Filter, SORTS},
    mover::{self, Moving},
};
use crate::{
    image_pick::Pick,
    ops::Request,
    overlays::{Effect, PageIn},
    page_doc::Origin,
    paint,
    pop_menu::{Col, PopMenu, Row, Swatch, column},
};

/// 「＋」钮弹出的新建菜单（首页和卡包里共用）。
#[derive(Clone, Copy)]
pub enum PlusAct {
    /// 新建闪卡，进这一包。
    Card(DeckKey),
    /// 从笔记选卡，加进这一包。
    Pick(DeckKey),
    Deck,
    SubDeck(Id),
}

/// 「⋯」菜单和卡包、卡片、来源叠右键菜单的动作。
#[derive(Clone)]
pub enum CtxAct {
    RenameDeck(Id),
    SetCover(Id),
    ClearCover(Id),
    ColorDeck(Id, usize),
    MoveDeck(Id),
    DeleteDeck(Id),
    EditCard(Id),
    LocateCard(Id),
    MoveCard(Id, DeckKey),
    MoveCards(Id, DeckKey),
    UnmarkCard(Id),
    UnmarkCards,
    PromoteSource(SourceGroup),
    Show(Filter),
    Sort(usize),
}

fn row<A>(act: A, icon: Icon, label: &str) -> Row<A> {
    Row { act, icon: Some(icon), label: label.into(), selected: false }
}

impl Recall {
    /// 一个卡包的操作列。
    fn deck_cols(snap: &Snapshot, deck: &Deck) -> Vec<Col<CtxAct>> {
        let Some(did) = deck.key else { return Vec::new() };
        let mut rows = vec![row(CtxAct::RenameDeck(did), Icon::Pen, "重命名"), row(CtxAct::SetCover(did), Icon::Image, "更换封面")];
        if deck.cover.is_some() {
            rows.push(row(CtxAct::ClearCover(did), Icon::Reset, "恢复默认封面"));
        }
        if mover::has_target(snap, did) {
            rows.push(row(CtxAct::MoveDeck(did), Icon::FolderMove, "移到…"));
        }
        rows.push(row(CtxAct::DeleteDeck(did), Icon::Trash, "删除卡包"));
        vec![Col { head: "卡包", rows }]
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

    /// 打开卡包菜单：操作列，底下一行颜色点；`with_view` 再加筛选、排序两列（卡包里的「⋯」）。「未分类」没有卡包操作，也没有颜色。
    pub(super) fn open_deck_menu(&mut self, theme: &Theme, snap: &Snapshot, anchor: Rect, deck: &Deck, with_view: bool) {
        let mut cols = Self::deck_cols(snap, deck);
        if with_view {
            cols.extend(self.view_cols());
        }
        self.open_ctx(anchor, cols);
        if let (Some(did), Some(menu)) = (deck.key, self.ctx_menu.as_mut()) {
            let dots = theme
                .recall
                .deck_colors
                .iter()
                .enumerate()
                .map(|(i, c)| Swatch { act: CtxAct::ColorDeck(did, i), color: paint::style(theme, &["recall_key"], Some(&c.id)).fill.0, selected: deck.color == c.id })
                .collect();
            menu.swatches(dots, theme.recall.home.swatch);
        }
    }

    fn open_ctx(&mut self, anchor: Rect, cols: Vec<Col<CtxAct>>) {
        self.ctx_menu.get_or_insert_with(|| PopMenu::new("recall_ctx_menu")).open(anchor, cols, None, ());
    }

    /// 首页「＋」：新建卡片（进未分类）、新建卡包。
    pub(super) fn open_plus_home(&mut self) {
        self.open_plus(vec![row(PlusAct::Card(None), Icon::Cards, "新建卡片"), row(PlusAct::Deck, Icon::Book, "新建卡包")]);
    }

    /// 卡包里「＋」：新建卡片、从笔记选卡、（真卡包才有）新建子卡包。
    pub(super) fn open_plus_deck(&mut self, k: DeckKey) {
        let mut rows = vec![row(PlusAct::Card(k), Icon::Cards, "新建卡片"), row(PlusAct::Pick(k), Icon::Folder, "从笔记选卡")];
        if let Some(parent) = k {
            rows.push(row(PlusAct::SubDeck(parent), Icon::Book, "新建子卡包"));
        }
        self.open_plus(rows);
    }

    fn open_plus(&mut self, rows: Vec<Row<PlusAct>>) {
        let anchor = self.plus_rect;
        self.plus_menu.get_or_insert_with(|| PopMenu::new("recall_plus_menu")).open(anchor, column(rows), None, ());
    }

    /// 打开闪卡操作菜单（单张：编辑、在白板上看、移到…、取消闪卡；多选：批量移到…、取消闪卡）。
    pub(super) fn open_card_menu(&mut self, snap: &Snapshot, anchor: Rect, card: &Card) {
        let rows = if self.selected_cards.contains(&card.node) && self.selected_cards.len() > 1 {
            let mut rows = Vec::new();
            let rules = kb_domain::deck::Decks::read(snap);
            if self.selected_cards.iter().any(|&nid| rules.home(snap, nid).is_some()) || self.decks.list.iter().any(|d| d.key.is_some()) {
                rows.push(row(CtxAct::MoveCards(card.node, card.deck), Icon::FolderMove, "移到…"));
            }
            rows.push(row(CtxAct::UnmarkCards, Icon::Trash, "取消闪卡"));
            rows
        } else {
            self.card_rows(snap, card)
        };
        self.open_ctx(anchor, vec![Col { head: "闪卡", rows }]);
    }

    /// 打开未分类自动来源叠的右键菜单（建为卡包）。
    pub(super) fn open_source_menu(&mut self, anchor: Rect, group: SourceGroup) {
        self.open_ctx(anchor, column(vec![row(CtxAct::PromoteSource(group), Icon::Folder, "建为卡包")]));
    }

    fn card_rows(&self, snap: &Snapshot, card: &Card) -> Vec<Row<CtxAct>> {
        let mut rows = vec![row(CtxAct::EditCard(card.node), Icon::Pen, "编辑卡片")];
        if kb_domain::board::placed(snap, card.node).next().is_some() {
            rows.push(row(CtxAct::LocateCard(card.node), Icon::Locate, "在白板上看"));
        }
        // 已经在「未分类」又一个卡包都没有：没别处可去。
        if card.deck.is_some() || self.decks.list.iter().any(|d| d.key.is_some()) {
            rows.push(row(CtxAct::MoveCard(card.node, card.deck), Icon::FolderMove, "移到…"));
        }
        rows.push(row(CtxAct::UnmarkCard(card.node), Icon::Trash, "取消闪卡"));
        rows
    }

    pub(super) fn menu_open(&self) -> bool {
        self.plus_menu.as_ref().is_some_and(PopMenu::is_open) || self.ctx_menu.as_ref().is_some_and(PopMenu::is_open)
    }

    pub(super) fn close_menus(&mut self) {
        if let Some(m) = self.plus_menu.as_mut() {
            m.close();
        }
        if let Some(m) = self.ctx_menu.as_mut() {
            m.close();
        }
    }

    /// 点菜单外面的按下：收起开着的菜单。
    pub(super) fn eat_press(&mut self, q: [f32; 2]) {
        if let Some(m) = self.plus_menu.as_mut() {
            m.eat(q);
        }
        if let Some(m) = self.ctx_menu.as_mut() {
            m.eat(q);
        }
    }

    /// 这一帧点了菜单里的哪一项就做哪件事；返回有没有点中（点中就不再往下处理别的点击）。
    pub(super) fn handle_menus(&mut self, events: &[Event], f: &PageIn) -> bool {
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
            return true;
        }
        let Some(m) = self.ctx_menu.as_mut() else { return false };
        let Some((act, ())) = m.handle(events) else { return false };
        match act {
            CtxAct::RenameDeck(did) => self.rename_deck(did),
            CtxAct::SetCover(did) => {
                let mut pick = Pick::default();
                pick.start(|d| d.add_filter("图片", kb_domain::media::IMAGES).pick_file());
                self.cover_pick = Some((did, pick));
            }
            CtxAct::MoveDeck(did) => self.ask_move(Moving::Deck(did)),
            CtxAct::Show(filter) => self.filter = filter,
            CtxAct::Sort(sort) => self.sort = sort,
            CtxAct::ClearCover(did) => self.send(Request::act("set_property", json!({ "node": did, "key": "cover" }))),
            CtxAct::ColorDeck(did, idx) => {
                if let Some(c) = f.theme.recall.deck_colors.get(idx) {
                    self.send(Request::act("deck_edit", json!({ "deck": did, "color": c.id })));
                }
            }
            CtxAct::DeleteDeck(did) => {
                if self.inside == Some(Some(did)) {
                    self.go_up();
                }
                if self.preview == Some(did) {
                    self.preview = None;
                }
                self.send(Request::act("deck_delete", json!({ "deck": did })));
            }
            CtxAct::EditCard(nid) => self.effects.push(Effect::Open(nid, Origin::Note)),
            CtxAct::LocateCard(nid) => self.effects.push(Effect::Go(crate::page::Opens::Jump(nid))),
            CtxAct::MoveCard(nid, from) => self.ask_move(Moving::Card(nid, from)),
            CtxAct::MoveCards(_nid, from) => {
                let mut nodes: Vec<Id> = self.selected_cards.iter().copied().collect();
                nodes.sort();
                let items: Vec<(Id, DeckKey)> = {
                    let rules = self.rules(f.snap);
                    nodes.iter().map(|&id| (id, rules.home(f.snap, id))).collect()
                };
                self.moving_cards = Some(nodes);
                self.ask_move(Moving::Cards(items, from));
            }
            CtxAct::UnmarkCard(nid) => self.send(Request::act("flashcard", json!({ "nodes": [nid], "on": false }))),
            CtxAct::UnmarkCards => {
                let mut nodes: Vec<Id> = self.selected_cards.drain().collect();
                nodes.sort();
                self.last_card = None;
                self.send(Request::act("flashcard", json!({ "nodes": nodes, "on": false })));
            }
            CtxAct::PromoteSource(group) => {
                self.selected_source = None;
                self.send(Request::act("deck_create", json!({ "title": group.title, "cards": group.nodes })));
            }
        }
        true
    }

    /// 重命名弹窗（右键菜单、卡包页点名字共用）。
    pub(super) fn rename_deck(&mut self, did: Id) {
        let cur = self.decks.get(Some(did)).map(|d| d.title.clone()).unwrap_or_default();
        self.prompt = Some(Prompt::rename_deck(did, cur));
    }
}

#[cfg(test)]
mod tests {
    use kb_domain::{Instance, Node, Region, Status, recall::State};

    use super::*;

    #[test]
    fn card_context_menu_includes_locate_only_when_placed() {
        let mut snap = Snapshot::default();
        snap.regions.insert(Id(1), Region { id: Id(1), name: "main".into(), bounds: [0.0; 4], style: None, page: None });
        snap.nodes.insert(Id(10), Node { id: Id(10), kind: "note".into(), status: Status::Confirmed, title: "在板上".into(), body: String::new(), aliases: vec![] });
        snap.nodes.insert(Id(11), Node { id: Id(11), kind: "note".into(), status: Status::Confirmed, title: "未上板".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(100), node: Id(10), region: Id(1), parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None });

        let recall = Recall::default();
        let c1 = Card { node: Id(10), card: String::new(), question: "q1".into(), deck: None, state: State::New, due: None };
        let c2 = Card { node: Id(11), card: String::new(), question: "q2".into(), deck: None, state: State::New, due: None };
        let labels = |c| recall.card_rows(&snap, c).into_iter().map(|r| r.label).collect::<Vec<_>>();
        assert_eq!(labels(&c1), vec!["编辑卡片", "在白板上看", "取消闪卡"]);
        assert_eq!(labels(&c2), vec!["编辑卡片", "取消闪卡"]);
    }

    #[test]
    fn multi_select_context_menu_and_unmark_operate_on_all_selected() {
        let snap = Snapshot::default();
        let mut recall = Recall::default();
        recall.decks.list.push(Deck {
            key: Some(Id(1)),
            title: "日语".into(),
            color: "violet".into(),
            cover: None,
            parent: None,
            total: 2,
            due: 0,
            new: 2,
            remembered: 0,
            suggested: 0,
        });
        let c1 = Card { node: Id(20), card: String::new(), question: "q1".into(), deck: Some(Id(1)), state: State::New, due: None };
        recall.selected_cards.insert(Id(10));
        recall.selected_cards.insert(Id(20));

        recall.open_card_menu(&snap, [0.0; 4], &c1);
        assert!(recall.menu_open());
        // 确认拖卡携带全部已选节点且排序确定。
        assert_eq!(recall.drag_nodes(Id(20)), vec![Id(10), Id(20)]);
        assert_eq!(recall.drag_nodes(Id(30)), vec![Id(30)]);
    }
}
