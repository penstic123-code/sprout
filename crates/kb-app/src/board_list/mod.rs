//! 白板页的"目录"档（design/space.md「第三种视图：目录 + 卡片流」）：左边白板树，右边所选白板的卡按子白板分节。
//! 盖层页表里的一页（overlays.rs），开着时白板不画、快捷键归它；和白板是同一份快照，不另存数据。
//! 这里管状态和这一帧的点击；列什么在 data.rs，摆哪在 place.rs，怎么画在 view.rs。
//! 要外壳做的事都走现成的 `Effect`：打开卡、"在白板上看"（`Opens::Jump`）、回白板档、做闪卡（`flashcard`）、搬卡（`Gather`）。

mod data;
mod place;
mod view;

use std::collections::{HashMap, HashSet};

use kb_domain::{Id, Snapshot};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Ui, id::Id as UiId};
use serde_json::json;

pub use place::switch_rect;

use crate::{
    board_picker::{self, BoardPicker, Choice, Key},
    inbox_page::Item,
    measure::Measure,
    ops::Request,
    overlays::{Effect, Overlay, PageIn},
    page::Opens,
    page_view::Origin,
    tree_rows::{Row, TreeNode},
};

fn id(part: &str) -> UiId {
    UiId::new("board_list").part(part)
}

/// 右上"白板 | 目录"（现有的分段控件）；list：现在在哪一档。
pub fn switch(ui: &mut Ui, theme: &Theme, area: Rect, d: f32, list: bool) {
    let r = switch_rect(theme, area, d);
    ui.segmented(id("switch"), r, &["白板", "目录"], usize::from(list));
    ui.claim(r);
}

/// 白板档里点了"目录"。
pub fn to_list(events: &[Event]) -> bool {
    events.contains(&Event::Picked(id("switch"), 1))
}

/// 树和分节：快照换了版本或换了一块白板才重算。
struct Built {
    rev: u64,
    board: Key,
    roots: Vec<TreeNode<Key>>,
    sections: Vec<data::Section>,
}

/// 在选中的卡上按下之后：挪过 `[ui.board_list_drag]` band 就算拖。
struct Drag {
    from: [f32; 2],
    on: bool,
    /// 指着树里的哪块白板。
    over: Option<Key>,
}

pub struct BoardList {
    open: bool,
    board: Key,
    /// 刚进来：树滚到当前白板、卡流回到顶。
    fresh: bool,
    /// 树里收起的、卡流里折起的节。
    closed: HashSet<Key>,
    folded: HashSet<Key>,
    /// 勾上的卡（实例）。
    picked: HashSet<Id>,
    /// "移到…"：切换白板那个弹层。
    picker: BoardPicker,
    built: Option<Built>,
    /// 画过的卡面（按节点记着，滚动时不每帧重新截正文）；快照一换整份丢掉。
    faces: HashMap<Id, Item>,
    measure: Measure,
    /// 这一帧树的行、摆出来的卡（实例, 节点），事件按下标认。
    tree: Vec<Row<Key>>,
    shown: Vec<(Id, Id)>,
    drag: Option<Drag>,
    /// 这一帧刚拖完松手：同一下的点击不算点卡。
    dragged: bool,
    out: Vec<Effect>,
}

impl Default for BoardList {
    fn default() -> Self {
        BoardList {
            open: false,
            board: Key::Main,
            fresh: false,
            closed: HashSet::new(),
            folded: HashSet::new(),
            picked: HashSet::new(),
            picker: BoardPicker::new("board_list_move"),
            built: None,
            faces: HashMap::new(),
            measure: Measure::default(),
            tree: Vec::new(),
            shown: Vec::new(),
            drag: None,
            dragged: false,
            out: Vec::new(),
        }
    }
}

impl BoardList {
    /// 进目录，停在白板 at（区域 id 或框实例；None = 主白板）。
    pub fn show(&mut self, snap: &Snapshot, at: Option<Id>) {
        self.open = true;
        self.fresh = true;
        self.built = None;
        self.board = at.map_or(Key::Main, |id| board_picker::key_of(snap, &Choice::Board { id, name: String::new() }));
    }

    /// "移到…"弹层开着：打字只归它的搜索框。
    pub fn picking(&self) -> bool {
        self.picker.is_open()
    }

    fn select(&mut self, key: Key) {
        if key != self.board {
            self.board = key;
            self.picked.clear();
            self.fresh = true;
        }
    }

    /// 勾上的卡搬到树里的这块白板。
    fn gather(&mut self, snap: &Snapshot, to: Key) {
        if let Some(to) = board_picker::space_of(snap, to) {
            self.out.push(Effect::Gather(std::mem::take(&mut self.picked), to));
        }
    }

    fn flashcards(&mut self, snap: &Snapshot) {
        let nodes: Vec<Id> = std::mem::take(&mut self.picked).into_iter().filter_map(|i| snap.instance(i)).map(|i| i.node).collect();
        self.out.push(Effect::Send(Request::Act("flashcard", json!({ "nodes": nodes, "on": true }))));
    }

    /// 截图、基准用：勾上摆出来的前 n 张。
    pub fn pick_first(&mut self, n: usize) {
        let cards = self.built.iter().flat_map(|b| &b.sections).flat_map(|s| &s.cards);
        self.picked = cards.take(n).map(|c| c.0).collect();
    }

    /// 截图用：开"移到…"弹层。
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
        self.drag = None;
        self.built = None;
        self.faces.clear();
    }

    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        self.draw(ui, f)
    }

    fn handle(&mut self, events: &[Event], f: &PageIn) {
        if let Some(choice) = self.picker.handle(events) {
            let key = board_picker::key_of(f.snap, &choice);
            self.gather(f.snap, key);
            return;
        }
        let dragged = std::mem::take(&mut self.dragged);
        for e in events {
            match *e {
                Event::Picked(i, 0) if i == id("switch") => self.out.push(Effect::Go(Opens::Page(crate::page::BOARD))),
                Event::Clicked(i) if i == id("move") => self.picker.toggle(),
                Event::Clicked(i) if i == id("flash") => self.flashcards(f.snap),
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

    /// Esc：先收弹层、放下拖着的卡、取消选择，最后回白板档。
    fn back(&mut self) {
        if self.picker.is_open() {
            self.picker.close();
        } else if self.drag.take().is_some() {
        } else if !self.picked.is_empty() {
            self.picked.clear();
        } else {
            self.out.push(Effect::Go(Opens::Page(crate::page::BOARD)));
        }
    }

    fn undo(&self) -> bool {
        true
    }
}

impl BoardList {
    /// 树的行、节头、卡和卡上两样东西的点击。
    fn clicked(&mut self, i: UiId, dragged: bool) {
        for (k, r) in self.tree.iter().enumerate() {
            let row = id("tree-row").child(k);
            if i == row.part("fold") {
                let key = r.key;
                if !self.closed.remove(&key) {
                    self.closed.insert(key);
                }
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
                return;
            }
        }
        for (k, &(inst, node)) in self.shown.iter().enumerate() {
            if i == id("check").child(k) {
                if !self.picked.remove(&inst) {
                    self.picked.insert(inst);
                }
            } else if i == id("go").child(k) {
                self.out.push(Effect::Go(Opens::Jump(node)));
            } else if i == id("card").child(k) && !dragged {
                self.out.push(Effect::Open(node, Origin::Note));
            } else {
                continue;
            }
            return;
        }
    }
}
