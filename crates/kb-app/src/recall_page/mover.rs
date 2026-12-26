//! 「移到…」弹层（卡包和单张闪卡共用，tree_popup.rs 的浏览式）：左边只列下面还有卡包可看的层级，点它只是打开看；
//! 右边铺那一层直接的下层卡包（mover_tiles.rs 画），点一块就搬进去，第一块"放在这里"= 搬进打开着的这一层本身。
//! 能放哪里只问 kb-domain `Decks::check_nest`（拖放也问它），放不了的不列；现在待着的地方打勾，选它 = 不动。
//! 顶层这一级：搬卡包就是放到顶层；闪卡没有"顶层"可放，那一格是「未分类」。卡包照 `Decks` 读出来的先后列。

use kb_domain::{Id, Snapshot, deck};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Icon, Ui};
use serde_json::{Value, json};

use crate::{
    measure::Measure,
    tree_popup::{Browse, TreePopup},
    tree_rows::TreeNode,
};

use super::{
    DeckKey, DeckList,
    mover_tiles::{self, Face, Tile},
};

/// 卡包 `moving` 能不能换到 `to`：规则允许，而且确实换了地方。
pub fn movable(rules: &deck::Decks, moving: Id, to: DeckKey) -> bool {
    rules.get(moving).is_some_and(|d| d.parent != to) && rules.check_nest(moving, to).is_ok()
}

/// 有没有别的地方可去（没有就不给「移到…」这一行）。
pub fn has_target(snap: &Snapshot, moving: Id) -> bool {
    let rules = deck::Decks::read(snap);
    std::iter::once(None).chain(rules.list.iter().map(|d| Some(d.id))).any(|to| movable(&rules, moving, to))
}

/// 在搬什么。
#[derive(Clone)]
pub enum Moving {
    Deck(Id),
    /// 闪卡（笔记 id）和它现在在哪一包。
    Card(Id, DeckKey),
    /// 混排网格多选搬卡：(每张卡的 id, 各自当前所在包) 与右键锚点卡所在包。
    Cards(Vec<(Id, DeckKey)>, DeckKey),
}

/// `parent` 直接的下层里能放进去的（`moving` = 在搬的卡包；搬闪卡是 None，哪包都能放）。
fn open_to(rules: &deck::Decks, parent: DeckKey, moving: Option<Id>) -> impl Iterator<Item = &deck::Deck> {
    rules.list.iter().filter(move |k| k.parent == parent && moving.is_none_or(|m| rules.check_nest(m, Some(k.id)).is_ok()))
}

/// `parent` 下面能放的卡包，带着各自的下面几层。
fn forest(rules: &deck::Decks, parent: DeckKey, moving: Option<Id>) -> Vec<TreeNode<DeckKey>> {
    open_to(rules, parent, moving).map(|k| TreeNode { kids: forest(rules, Some(k.id), moving), ..TreeNode::leaf(Some(k.id), k.title.clone()) }).collect()
}

/// 左边树只留下面还有卡包的。
fn openable(nodes: &[TreeNode<DeckKey>]) -> Vec<TreeNode<DeckKey>> {
    nodes.iter().filter(|n| !n.kids.is_empty()).map(|n| TreeNode { kids: openable(&n.kids), ..TreeNode::leaf(n.key, n.name.clone()) }).collect()
}

/// 打开哪一层铺出来的卡包最多，是几个。
fn widest(nodes: &[TreeNode<DeckKey>]) -> usize {
    nodes.iter().map(|n| widest(&n.kids)).fold(nodes.len(), usize::max)
}

/// 树里一共几行。
fn lines(nodes: &[TreeNode<DeckKey>]) -> usize {
    nodes.iter().map(|n| 1 + lines(&n.kids)).sum()
}

pub struct Mover {
    what: Moving,
    pop: TreePopup<DeckKey>,
    /// 上一帧右边铺的每一块搬去哪（和 `mover_tiles::id` 同序）。
    tiles: Vec<DeckKey>,
    /// 刚打开：把现在待着的那一块滚到看得见。
    fresh: bool,
    /// 卡包规则，按快照版本缓存（每帧重读整个快照太贵，快照没换就不重算）。
    rules: Option<(u64, std::rc::Rc<deck::Decks>)>,
}

impl Mover {
    pub fn open(what: Moving) -> Self {
        let mut pop = TreePopup::new("recall_mover", "搜索卡包…", "没有匹配的卡包");
        pop.open();
        Self { what, pop, tiles: Vec::new(), fresh: true, rules: None }
    }

    pub fn is_open(&self) -> bool {
        self.pop.is_open()
    }

    /// 截图用：当作已经打了这些字。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn set_query(&mut self, q: &str) {
        self.pop.set_query(q);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, m: &mut Measure, d: f32, win: [f32; 2], snap: &Snapshot, shown: &DeckList, pointer: Option<[f32; 2]>) {
        let rules = match &self.rules {
            Some((rev, r)) if *rev == snap.rev => r.clone(),
            _ => {
                let r = std::rc::Rc::new(deck::Decks::read(snap));
                self.rules = Some((snap.rev, r.clone()));
                r
            }
        };
        // moving：在搬的卡包；home：现在待着的地方。
        let (moving, home) = match &self.what {
            Moving::Deck(id) => {
                let Some(deck) = rules.get(*id) else {
                    self.pop.close();
                    return;
                };
                (Some(*id), deck.parent)
            }
            Moving::Card(_, from) | Moving::Cards(_, from) => (None, *from),
        };
        let card = moving.is_none();
        let all = forest(&rules, None, moving);
        let inner = openable(&all);
        // 一层嵌套都没有（左边只剩顶层）就不要左栏。
        let side = (!inner.is_empty()).then(|| theme.ui_style("recall_mover_side", &[]).size[0] * d);
        // 纸的大小：右边按铺得最多的那一层算（换层看时纸不跳），有左栏时也让树尽量摆得下。
        let tree_h = side.map_or(0.0, |_| (lines(&inner) + 1) as f32 * ui.size("list_item")[1]);
        let [grid_w, grid_h] = mover_tiles::natural(theme, d, widest(&all) + 1);
        let [min_w, min_h] = theme.ui_style("recall_mover_body", &[]).size.map(|v| v * d);
        let tree = [TreeNode { kids: inner, ..TreeNode::leaf(None, "顶层") }];
        let mut found = vec![TreeNode::leaf(None, if card { "未分类" } else { "顶层" })];
        found.extend(all);
        // 打开时停在能看见"现在待着的地方"那一块的一层：它的上一层。
        let start = home.and_then(|h| rules.get(h)?.parent);
        let browse = Browse {
            tree: &tree,
            found: &found,
            start: &start,
            side,
            body: [grid_w.max(min_w), grid_h.max(tree_h).max(min_h)],
            max: theme.ui_style("recall_mover", &[]).size.map(|v| v * d),
        };
        let icon = |k: &DeckKey| Some(if k.is_some() { Icon::Book } else { Icon::Cards });
        let reveal = std::mem::take(&mut self.fresh);
        let tiles = &mut self.tiles;
        tiles.clear();
        let what = &self.what;
        let is_current = |level: DeckKey| match what {
            Moving::Cards(items, _) => !items.is_empty() && items.iter().all(|(_, d)| *d == level),
            _ => home == level,
        };
        let mut right = |ui: &mut Ui, view: Rect, level: &DeckKey| {
            let name = if card && level.is_none() { "未分类" } else { "放在这里" };
            let mut made = vec![Tile { name, face: Face::Here(Icon::Inbox), current: is_current(*level) }];
            tiles.push(*level);
            for k in open_to(&rules, *level, moving) {
                let color = shown.get(Some(k.id)).map_or("", |d| d.color.as_str());
                made.push(Tile { name: &k.title, face: Face::Deck(color), current: is_current(Some(k.id)) });
                tiles.push(Some(k.id));
            }
            // 每一层各记各的滚动位置。
            let scroll = kb_ui::Id::new("recall_mover_grid").child(level.map_or(0, |k| k.seed() as usize));
            mover_tiles::draw(ui, theme, m, d, view, scroll, &made, reveal);
        };
        self.pop.browse(ui, theme, d, win, &browse, Some(&home), pointer, &icon, &mut right);
    }

    /// 选好了、而且确实换了地方：返回要交给 `deck_move` 的参数。
    pub fn handle(&mut self, events: &[Event], snap: &Snapshot) -> Option<Value> {
        let clicked = (0..self.tiles.len()).find(|&n| events.iter().any(|e| matches!(e, Event::Clicked(i) if *i == mover_tiles::id(n))));
        let to = match clicked {
            Some(n) if self.pop.is_open() => {
                self.pop.close();
                self.tiles[n]
            }
            _ => self.pop.handle(events)?,
        };
        match &self.what {
            Moving::Deck(moving) => movable(&deck::Decks::read(snap), *moving, to).then(|| json!({ "move_deck": moving, "deck": to })),
            Moving::Card(node, from) => (to != *from).then(|| match to {
                Some(id) => json!({ "cards": [node], "deck": id }),
                None => json!({ "cards": [node] }),
            }),
            Moving::Cards(items, _) => {
                let move_ids: Vec<Id> = items.iter().filter(|(_, from)| *from != to).map(|(id, _)| *id).collect();
                (!move_ids.is_empty()).then(|| match to {
                    Some(id) => json!({ "cards": move_ids, "deck": id }),
                    None => json!({ "cards": move_ids }),
                })
            }
        }
    }

    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        self.pop.field(ctx, theme, dpr);
    }

    #[cfg(test)]
    pub(super) fn tiles_for_test(&mut self, tiles: Vec<DeckKey>) {
        self.tiles = tiles;
    }
}
