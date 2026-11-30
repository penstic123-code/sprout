//! 「移到…」弹层（卡包和单张闪卡共用）：树形选择弹层（tree_popup.rs，同切换白板）里列能去的地方，右边画停着那一包。
//! 搬卡包：顶层和它下面的卡包，哪里能放只问 kb-domain `Decks::check_nest`（拖放也问它）。
//! 搬闪卡：两层卡包的整棵树加「未分类」，哪一包都能放。选回原来的地方 = 不动。

use kb_domain::{Id, Snapshot, deck};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Icon, Ui};
use serde_json::{Value, json};

use crate::{tree_popup::TreePopup, tree_rows::TreeNode};

use super::{DeckKey, Decks, folder};

/// 卡包 `moving` 能不能换到 `to`：规则允许，而且确实换了地方。
pub fn movable(rules: &deck::Decks, moving: Id, to: DeckKey) -> bool {
    rules.get(moving).is_some_and(|d| d.parent != to) && rules.check_nest(Some(moving), to).is_ok()
}

/// 有没有别的地方可去（没有就不给「移到…」这一行）。
pub fn has_target(snap: &Snapshot, moving: Id) -> bool {
    let rules = deck::Decks::read(snap);
    std::iter::once(None).chain(rules.list.iter().map(|d| Some(d.id))).any(|to| movable(&rules, moving, to))
}

/// 在搬什么。
#[derive(Clone, Copy)]
pub enum Moving {
    Deck(Id),
    /// 闪卡（笔记 id）和它现在在哪一包。
    Card(Id, DeckKey),
}

pub struct Mover {
    what: Moving,
    pop: TreePopup<DeckKey>,
}

/// `parent` 下面的卡包，带着各自的下一层。
fn branch(rules: &deck::Decks, parent: Option<Id>) -> Vec<TreeNode<DeckKey>> {
    rules.list.iter().filter(|k| k.parent == parent).map(|k| TreeNode { kids: branch(rules, Some(k.id)), ..TreeNode::leaf(Some(k.id), k.title.clone()) }).collect()
}

impl Mover {
    pub fn open(what: Moving) -> Self {
        let mut pop = TreePopup::new("recall_mover", "搜索卡包…", "没有匹配的卡包");
        pop.open();
        Self { what, pop }
    }

    pub fn is_open(&self) -> bool {
        self.pop.is_open()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, d: f32, win: [f32; 2], snap: &Snapshot, shown: &Decks, pointer: Option<[f32; 2]>) {
        let rules = deck::Decks::read(snap);
        // home：现在待着的地方，也列出来（标成当前项），看得出是从哪搬走。
        let (home, roots) = match self.what {
            Moving::Deck(moving) => {
                let Some(home) = rules.get(moving).map(|k| k.parent) else {
                    self.pop.close();
                    return;
                };
                let kids = rules
                    .list
                    .iter()
                    .filter(|k| k.id != moving && (home == Some(k.id) || movable(&rules, moving, Some(k.id))))
                    .map(|k| TreeNode::leaf(Some(k.id), k.title.clone()))
                    .collect();
                (home, vec![TreeNode { kids, ..TreeNode::leaf(None, "顶层") }])
            }
            Moving::Card(_, from) => {
                let mut roots = branch(&rules, None);
                roots.push(TreeNode::leaf(None, "未分类"));
                (from, roots)
            }
        };
        // None 这一行：搬卡包时是"顶层"（不是一包，没有预览），搬闪卡时是「未分类」。
        let card = matches!(self.what, Moving::Card(..));
        let icon = move |k: &DeckKey| Some(match k {
            Some(_) => Icon::Book,
            None if card => Icon::Inbox,
            None => Icon::Cards,
        });
        let mut preview = |ui: &mut Ui, view: Rect, k: &DeckKey| {
            let Some(target) = shown.get(*k).filter(|_| card || k.is_some()) else { return };
            let [w, h] = theme.ui_style("recall_folder", &[]).size.map(|v| v * d);
            let (x, y) = ((view[0] + view[2] - w) / 2.0, (view[1] + view[3] - h) / 2.0);
            let mut out = Vec::new();
            folder::draw(&mut out, theme, target, [x, y, x + w, y + h], 0.0, false, d);
            ui.prims(out);
        };
        self.pop.frame(ui, theme, d, win, &roots, Some(&home), pointer, &icon, &mut preview);
    }

    /// 选好了、而且确实换了地方：返回要交给 `deck_move` 的参数。
    pub fn handle(&mut self, events: &[Event], snap: &Snapshot) -> Option<Value> {
        let to = self.pop.handle(events)?;
        match self.what {
            Moving::Deck(moving) => movable(&deck::Decks::read(snap), moving, to).then(|| json!({ "move_deck": moving, "deck": to })),
            Moving::Card(node, from) => (to != from).then(|| match to {
                Some(id) => json!({ "cards": [node], "deck": id }),
                None => json!({ "cards": [node] }),
            }),
        }
    }

    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        self.pop.field(ctx, theme, dpr);
    }
}
