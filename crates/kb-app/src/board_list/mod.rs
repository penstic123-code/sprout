//! 白板页的"目录"档（design/space.md「第三种视图：目录 + 卡片流」）：左边白板树（下面接"导入的资料"那一枝），
//! 右边选中那一格的卡按子层分节。盖层页表里的一页（overlays.rs），开着时白板不画、快捷键归它；和白板是同一份快照，不另存数据。
//! 这里管状态和这一帧的点击；列什么在 data.rs（导入那一枝在 imports.rs），摆哪在 place.rs，怎么画在 view.rs。
//! 要外壳做的事都走现成的 `Effect`：打开卡、"在白板上看"（`Opens::JumpInst`）、回白板档、做闪卡（`flashcard`）、搬卡（`Gather`）。

mod data;
mod imports;
mod place;
mod view;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use kb_domain::{Id, Snapshot};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, id::Id as UiId};
use serde_json::json;

pub use place::switch_rect;
use data::Spot;

use crate::{
    board_picker::{self, BoardPicker, Key},
    inbox_page::Item,
    measure::Measure,
    ops::Request,
    overlays::{Effect, Overlay, PageIn},
    page::Opens,
    page_doc::Origin,
    pop_menu::{PopMenu, Row},
    tree_rows::{Row as TreeRowItem, TreeNode},
};

fn id(part: &str) -> UiId {
    UiId::new("board_list").part(part)
}

/// 右上"白板 | 目录"：两颗图标钮，当前那一档垫底；名字悬停才出，落在钮下面（`[toolbar] tags` 的 board / toc）。list：现在在哪一档。
pub fn switch(ui: &mut Ui, theme: &Theme, area: Rect, d: f32, list: bool, m: &mut Measure) {
    let r = switch_rect(theme, area, d);
    let mid = (r[0] + r[2]) / 2.0;
    let cells = [("board", Icon::Board, [r[0], r[1], mid, r[3]]), ("list", Icon::Tree, [mid, r[1], r[2], r[3]])];
    let tag_gap = theme.ui_style("toolbar_note", &[]).padding * d + ui.size("toolbar_tag")[1];
    for (k, (name, icon, cell)) in cells.into_iter().enumerate() {
        ui.icon_button(switch_id(name), cell, icon, Flags { selected: (k == 1) == list, disabled: false });
        let tag = theme.toolbar.tag(if k == 0 { "board" } else { "toc" });
        ui.hover_tag(switch_id(name), cell, [(cell[0] + cell[2]) / 2.0, cell[3] + tag_gap], tag, "toolbar_tag", m);
    }
}

fn switch_id(name: &str) -> UiId {
    id("switch").part(name)
}

/// 白板档里点了"目录"。
pub fn to_list(events: &[Event]) -> bool {
    events.contains(&Event::Clicked(switch_id("list")))
}

#[derive(Clone, Copy)]
pub(super) enum CardAct {
    Open,
    Locate(Id),
    Flashcard(bool),
    Move,
    Delete,
}

/// 树和分节：快照换了版本才重建树，换了选中的一格才重分节。
struct Built {
    rev: u64,
    board: Spot,
    /// 白板树（分节用）和接上导入那一枝的整棵树（画用）。
    boards: Vec<TreeNode<Key>>,
    roots: Vec<TreeNode<Spot>>,
    imported: Option<imports::Folder>,
    sections: Vec<data::Section>,
}

/// 卡流摆好的版面按这几样认：没变就沿用，几千张时不每帧重摆。
#[derive(Clone, Copy, PartialEq)]
struct FlowKey {
    serial: u64,
    width: u32,
    dpr: u32,
    theme: u64,
}

/// 单张可直接拖。起点在勾选范围内才带上整组。
struct Drag {
    key: Id,
    press: crate::press::Press,
    /// 指着树里的哪块白板。
    over: Option<Key>,
}

pub struct BoardList {
    /// 卡面样式覆盖的缓存（card_looks.rs），每帧先 sync。
    looks: crate::card_looks::Looks,
    open: bool,
    board: Spot,
    /// 进目录时指定的白板（区域 id 或框实例；Some(None) = 主白板）：主白板叫什么要读设置，下一帧画之前才换成树里的键。
    want: Option<Option<Id>>,
    /// 目录列的是哪个世界（那棵树的根键）：进目录时按眼前那块白板定，开着期间不变。
    world: Option<Key>,
    /// "查看"带来的卡：下一次建好树就选中装得下它们的那一层。
    reveal: Option<Arc<[Id]>>,
    /// 刚进来：树滚到当前白板、卡流回到顶。
    fresh: bool,
    /// 树里收起的、卡流里折起的节。
    closed: HashSet<Spot>,
    folded: HashSet<Spot>,
    /// 勾上的卡（`data::Card::key`）。
    picked: HashSet<Id>,
    /// "移到…"：切换白板那个弹层。
    picker: BoardPicker,
    built: Option<Built>,
    /// 分节每换一次、节每折开一次加一（卡流版面按它认旧没旧）。
    serial: u64,
    flow: Option<(FlowKey, place::Flow)>,
    records: imports::Cache,
    /// 画过的卡面（按节点记着，滚动时不每帧重新截正文）；快照一换整份丢掉。
    faces: HashMap<Id, Item>,
    measure: Measure,
    /// 树里展开着的行（树换了、开合了才重列）、这一帧摆出来的卡，事件按下标认。
    tree: Vec<TreeRowItem<Spot>>,
    tree_stale: bool,
    shown: Vec<data::Card>,
    card_menu: Option<PopMenu<CardAct, data::Card>>,
    drag: Option<Drag>,
    /// 这一帧刚拖完松手：同一下的点击不算点卡。
    dragged: bool,
    out: Vec<Effect>,
}

impl Default for BoardList {
    fn default() -> Self {
        BoardList {
            looks: Default::default(),
            open: false,
            board: Spot::Board(Key::Main),
            reveal: None,
            fresh: false,
            want: None,
            world: None,
            closed: HashSet::new(),
            folded: HashSet::new(),
            picked: HashSet::new(),
            picker: BoardPicker::new("board_list_move"),
            built: None,
            serial: 0,
            flow: None,
            records: imports::Cache::default(),
            faces: HashMap::new(),
            measure: Measure::default(),
            tree: Vec::new(),
            tree_stale: true,
            shown: Vec::new(),
            card_menu: None,
            drag: None,
            dragged: false,
            out: Vec::new(),
        }
    }
}

impl BoardList {
    /// 进目录，停在白板 at（区域 id 或框实例；None = 主白板）。
    pub fn show(&mut self, at: Option<Id>) {
        self.open = true;
        self.fresh = true;
        self.built = None;
        self.world = None;
        self.want = Some(at);
    }

    /// 进目录后停在"导入的资料"里装得下这些卡的那一层（导入结果行的"查看"）。
    pub fn reveal(&mut self, cards: Arc<[Id]>) {
        self.reveal = Some(cards);
        self.built = None;
    }

    /// "移到…"弹层开着：打字只归它的搜索框。
    pub fn picking(&self) -> bool {
        self.picker.is_open()
    }

    fn select(&mut self, key: Spot) {
        if key != self.board {
            self.board = key;
            self.picked.clear();
            self.card_menu = None;
            self.fresh = true;
        }
    }

    /// 勾上的卡，按列出来的顺序（取走勾选）。
    fn take_picked(&mut self) -> Vec<data::Card> {
        let picked = std::mem::take(&mut self.picked);
        self.built.iter().flat_map(|b| &b.sections).flat_map(|s| &s.cards).filter(|c| picked.contains(&c.key)).copied().collect()
    }

    pub(crate) fn carrying(&self) -> bool {
        self.drag.as_ref().is_some_and(|drag| drag.press.moved)
    }

    pub(crate) fn cancel_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    /// 勾上的卡搬到树里的这块白板：已经在白板上的挪过去，还没上板的摆上去。
    fn gather(&mut self, snap: &Snapshot, main: &str, to: Key) {
        let cards = self.take_picked();
        self.gather_cards(snap, main, to, &cards);
    }

    fn gather_cards(&mut self, snap: &Snapshot, main: &str, to: Key, cards: &[data::Card]) {
        if !cards.is_empty() && let Some(to) = board_picker::space_of(snap, main, to) {
            let moving = cards.iter().filter_map(|c| c.inst).collect();
            let bringing = cards.iter().filter(|c| c.inst.is_none()).map(|c| c.node).collect();
            self.out.push(Effect::Gather(moving, bringing, to));
        }
    }

    fn flashcards(&mut self) {
        let nodes: Vec<Id> = self.take_picked().into_iter().map(|c| c.node).collect();
        self.out.push(Effect::Send(Request::act("flashcard", json!({ "nodes": nodes, "on": true }))));
    }

    /// 截图、基准用：勾上摆出来的前 n 张。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn pick_first(&mut self, n: usize) {
        let cards = self.built.iter().flat_map(|b| &b.sections).flat_map(|s| &s.cards);
        self.picked = cards.take(n).map(|c| c.key).collect();
    }

    /// 截图用：开"移到…"弹层。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn open_picker(&mut self) {
        self.picker.toggle();
    }
}

impl Overlay for BoardList {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        self.open = false;
        self.picked.clear();
        self.picker.close();
        self.card_menu = None;
        self.drag = None;
        self.built = None;
        self.flow = None;
        self.faces.clear();
    }

    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        self.draw(ui, f)
    }

    fn handle(&mut self, events: &[Event], f: &PageIn) {
        if let Some((act, card)) = self.card_menu.as_mut().and_then(|m| m.handle(events)) {
            self.run_card_act(act, card);
            return;
        }
        if let Some(choice) = self.picker.handle(events) {
            let key = board_picker::key_of(f.snap, &f.settings.space.default_board, &choice);
            self.gather(f.snap, &f.settings.space.default_board, key);
            return;
        }
        let dragged = std::mem::take(&mut self.dragged);
        for e in events {
            match *e {
                Event::Clicked(i) if i == switch_id("board") => self.out.push(Effect::Go(Opens::Page(crate::page::BOARD))),
                Event::Clicked(i) if i == id("move") => self.picker.toggle(),
                Event::Clicked(i) if i == id("flash") => self.flashcards(),
                Event::Clicked(i) if i == id("none") => self.picked.clear(),
                Event::Clicked(i) => self.clicked(i, dragged),
                _ => {}
            }
        }
    }

    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        self.picker.field(ctx, f.theme, f.dpr);
    }

    fn take(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.out)
    }

    /// Esc：先收弹层、放下拖着的卡、取消选择；都没有就交给外壳回上一页。
    fn back(&mut self) -> bool {
        if self.picker.is_open() {
            self.picker.close();
        } else if self.card_menu.as_mut().is_some_and(PopMenu::close) {
        } else if self.drag.take().is_some() {
        } else if !self.picked.is_empty() {
            self.picked.clear();
        } else {
            return false;
        }
        true
    }

    fn undo(&self) -> bool {
        true
    }
}

impl BoardList {
    pub(super) fn card_menu_rows(snap: &Snapshot, card: data::Card) -> Vec<Row<CardAct>> {
        let row = |act, icon, label: &str| Row { act, icon: Some(icon), label: label.into(), selected: false };
        let is_flash = snap.nodes.get(&card.node).is_some_and(|n| kb_domain::deck::mark(snap, n).is_some());
        let flash = if is_flash { row(CardAct::Flashcard(false), Icon::Cards, "取消闪卡") } else { row(CardAct::Flashcard(true), Icon::Cards, "闪卡") };
        let mut rows = vec![row(CardAct::Open, Icon::Expand, "打开")];
        if let Some(inst) = card.inst {
            rows.push(row(CardAct::Locate(inst), Icon::Locate, "在白板上看"));
        }
        rows.extend([flash, row(CardAct::Move, Icon::FolderMove, "移到…"), row(CardAct::Delete, Icon::Trash, "删除")]);
        rows
    }

    fn run_card_act(&mut self, act: CardAct, card: data::Card) {
        match act {
            CardAct::Open => self.out.push(Effect::Open(card.node, Origin::Note)),
            CardAct::Locate(inst) => self.out.push(Effect::Go(Opens::JumpInst(inst))),
            CardAct::Flashcard(on) => self.out.push(Effect::Send(Request::act("flashcard", json!({ "nodes": [card.node], "on": on })))),
            CardAct::Move => {
                self.picked = [card.key].into();
                self.picker.toggle();
            }
            CardAct::Delete => {
                self.picked.remove(&card.key);
                let args = match card.inst {
                    Some(inst) => json!({ "instances": [inst] }),
                    None => json!({ "nodes": [card.node] }),
                };
                self.out.push(Effect::Send(Request::act("delete", args)));
                self.out.push(Effect::Notice("已删除".into()));
            }
        }
    }

    /// 树的行、节头、卡和卡上两样东西的点击。
    fn clicked(&mut self, i: UiId, dragged: bool) {
        for (k, r) in self.tree.iter().enumerate() {
            let row = id("tree-row").child(k);
            if i == row.part("fold") {
                let key = r.key;
                if !self.closed.remove(&key) {
                    self.closed.insert(key);
                }
                self.tree_stale = true;
                return;
            }
            if i == row {
                let key = r.key;
                self.select(key);
                return;
            }
        }
        for (k, s) in self.built.iter().flat_map(|b| &b.sections).enumerate() {
            let head = id("head").child(k);
            if i == head || i == head.part("fold") {
                if !self.folded.remove(&s.key) {
                    self.folded.insert(s.key);
                }
                self.serial += 1;
                return;
            }
        }
        for (k, c) in self.shown.iter().enumerate() {
            if i == id("check").child(k) {
                if !self.picked.remove(&c.key) {
                    self.picked.insert(c.key);
                }
            } else if i == id("go").child(k) {
                if let Some(inst) = c.inst {
                    self.out.push(Effect::Go(Opens::JumpInst(inst)));
                }
            } else if i == id("card").child(k) && !dragged {
                self.out.push(Effect::Open(c.node, Origin::Note));
            } else {
                continue;
            }
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kb_domain::{Instance, Node, Region, Status, board};

    #[test]
    fn clicking_go_on_card_in_second_board_jumps_to_that_boards_instance() {
        let mut snap = Snapshot::default();
        snap.regions.insert(Id(1), Region { id: Id(1), name: "main".into(), bounds: [0.0; 4], style: None, page: None });
        for (n, kind, title) in [(10, board::KIND, "甲板"), (11, board::KIND, "乙板"), (20, "note", "双处卡")] {
            snap.nodes.insert(Id(n), Node { id: Id(n), kind: kind.into(), status: Status::Confirmed, title: title.into(), body: String::new(), aliases: vec![] });
        }
        snap.instances = vec![
            Instance { id: Id(100), node: Id(10), region: Id(1), parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None },
            Instance { id: Id(101), node: Id(11), region: Id(1), parent: None, pos: [400.0, 0.0], size: None, style: None, pad: None, z: None },
            Instance { id: Id(200), node: Id(20), region: Id(1), parent: Some(Id(100)), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None },
            Instance { id: Id(201), node: Id(20), region: Id(1), parent: Some(Id(101)), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None },
        ];
        let mut list = BoardList::default();
        list.show(Some(Id(101)));
        let roots = board_picker::forest(&snap, None);
        let secs = data::sections(&snap, "main", &roots, Key::Board(Id(101)), 40.0);
        list.shown = secs[0].cards.clone();
        list.clicked(id("go").child(0), false);
        let effects = list.take();
        assert_eq!(effects.len(), 1);
        assert!(matches!(effects[0], Effect::Go(Opens::JumpInst(Id(201)))));
    }

    #[test]
    fn card_context_menu_builds_rows_and_dispatches_actions() {
        let mut snap = Snapshot::default();
        snap.nodes.insert(Id(10), Node { id: Id(10), kind: "note".into(), status: Status::Confirmed, title: "未标".into(), body: String::new(), aliases: vec![] });
        snap.nodes.insert(Id(11), Node { id: Id(11), kind: "note".into(), status: Status::Confirmed, title: "已标".into(), body: String::new(), aliases: vec![] });
        snap.props.insert(Id(11), vec![(kb_domain::deck::MARK.into(), kb_domain::deck::Mark::Card.raw())]);

        let placed = data::Card { node: Id(10), inst: Some(Id(100)), key: Id(100) };
        let unplaced = data::Card { node: Id(11), inst: None, key: Id(11) };
        let labels = |c| BoardList::card_menu_rows(&snap, c).into_iter().map(|r| r.label).collect::<Vec<_>>();
        assert_eq!(labels(placed), vec!["打开", "在白板上看", "闪卡", "移到…", "删除"]);
        assert_eq!(labels(unplaced), vec!["打开", "取消闪卡", "移到…", "删除"]);

        let mut list = BoardList::default();
        list.run_card_act(CardAct::Open, placed);
        list.run_card_act(CardAct::Locate(Id(100)), placed);
        list.run_card_act(CardAct::Flashcard(true), placed);
        list.run_card_act(CardAct::Move, placed);
        assert!(list.picked.contains(&Id(100)));
        assert!(list.picking());
        list.run_card_act(CardAct::Delete, placed);
        assert!(!list.picked.contains(&Id(100)));
        let effs = list.take();
        assert!(matches!(effs[0], Effect::Open(Id(10), Origin::Note)));
        assert!(matches!(effs[1], Effect::Go(Opens::JumpInst(Id(100)))));
        assert!(matches!(effs[2], Effect::Send(_)));
        assert!(matches!(effs[3], Effect::Send(_)));
        assert!(matches!(effs[4], Effect::Notice(_)));
    }
}
