//! 卡包的「移到…」弹层：树形选择弹层（tree_popup.rs，同切换白板）里列能放进去的地方——顶层和它下面的卡包，
//! 右边画停着那一包。哪里能放只问 kb-domain `Decks::check_nest`，拖放也问它。

use kb_domain::{Id, Snapshot, deck};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Icon, Ui};

use crate::{measure::Measure, tree_popup::TreePopup, tree_rows::TreeNode};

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

pub struct Mover {
    pub deck: Id,
    pop: TreePopup<DeckKey>,
}

impl Mover {
    pub fn open(deck: Id) -> Self {
        let mut pop = TreePopup::new("recall_mover", "搜索卡包…", "没有匹配的卡包");
        pop.open();
        Self { deck, pop }
    }

    pub fn is_open(&self) -> bool {
        self.pop.is_open()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, d: f32, win: [f32; 2], snap: &Snapshot, shown: &Decks, measure: &mut Measure, pointer: Option<[f32; 2]>) {
        let rules = deck::Decks::read(snap);
        let Some(home) = rules.get(self.deck).map(|k| k.parent) else {
            self.pop.close();
            return;
        };
        let moving = self.deck;
        // 现在待着的地方也列出来（标成当前项），看得出是从哪搬走。
        let kids = rules
            .list
            .iter()
            .filter(|k| k.id != moving && (home == Some(k.id) || movable(&rules, moving, Some(k.id))))
            .map(|k| TreeNode::leaf(Some(k.id), k.title.clone()))
            .collect();
        let roots = [TreeNode { kids, ..TreeNode::leaf(None, "顶层") }];
        let icon = |k: &DeckKey| Some(if k.is_some() { Icon::Book } else { Icon::Cards });
        let mut preview = |ui: &mut Ui, view: Rect, k: &DeckKey| {
            let Some(target) = k.and_then(|id| shown.get(Some(id))) else { return };
            let [w, h] = theme.ui_style("recall_folder", &[]).size.map(|v| v * d);
            let (x, y) = ((view[0] + view[2] - w) / 2.0, (view[1] + view[3] - h) / 2.0);
            let mut out = Vec::new();
            folder::draw(&mut out, theme, measure, target, [x, y, x + w, y + h], 0.0, false, d);
            ui.prims(out);
        };
        self.pop.frame(ui, theme, d, win, &roots, Some(&home), pointer, &icon, &mut preview);
    }

    /// 选好了就返回目标。
    pub fn handle(&mut self, events: &[Event]) -> Option<DeckKey> {
        self.pop.handle(events)
    }

    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        self.pop.field(ctx, theme, dpr);
    }
}
