//! 选白板的弹层（阅读页、演示白板弹窗、目录视图的"移到…"共用，只有这一份）：这里只管"有哪些白板、怎么成树、预览哪一块"，
//! 弹层本身是 tree_popup.rs。目录视图左边那棵树（board_list/）也从这里的 `forest` 取。树按真实层级：区域是根，框（子白板）挂在它所在的区域或父框下；
//! 还没保留的 AI 演示板不在地图上，不进这棵树（`board::frames` 已排除）。每块白板只出现一次，只有"最近用过"可以重复（带着所在位置，同名的才分得清）。

use std::{collections::{HashMap, HashSet}, sync::Arc};

use kb_domain::{Id, Instance, Snapshot, board};
use kb_scene::draw::{Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Event, Icon, Ui};

use crate::{
    chat::preview::Previews,
    tree_popup::TreePopup,
    tree_rows::{self, TreeNode},
};

/// 切换器里可选的一项。
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Choice {
    /// 书本专属白板（仅阅读页置顶）。
    Book,
    /// 新建独立演示白板（仅对话演示弹窗置顶）。
    NewDemo,
    /// 主白板。
    Main,
    /// 任意具体白板（区域 id、框实例 id 或演示板枢纽卡 id）。
    Board { id: Id, name: String },
}

/// 置顶入口配置。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Demo,
    Read,
    /// 目录视图把选中的卡移到哪（board_list/）：没有置顶项。
    Move,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    NewDemo,
    Book,
    Main,
    Board(Id),
    /// 分组小标题（第几个）。
    Heading(u8),
}

/// 最近用过最多列几个。
const RECENT: usize = 3;

/// 框实例按（区域, 父框）分好。没名字的框自己不列，它里面的提上来。
struct Frames<'a> {
    snap: &'a Snapshot,
    kids: HashMap<(Id, Option<Id>), Vec<&'a Instance>>,
}

impl<'a> Frames<'a> {
    fn of(snap: &'a Snapshot) -> Self {
        let mut kids: HashMap<(Id, Option<Id>), Vec<&Instance>> = HashMap::new();
        for i in board::frames(snap) {
            kids.entry((i.region, i.parent)).or_default().push(i);
        }
        Self { snap, kids }
    }

    fn under(&self, region: Id, parent: Option<Id>, seen: &mut HashSet<Id>) -> Vec<TreeNode<Key>> {
        let mut out = Vec::new();
        for i in self.kids.get(&(region, parent)).into_iter().flatten() {
            if !seen.insert(i.id) {
                continue;
            }
            let kids = self.under(region, Some(i.id), seen);
            match self.snap.nodes.get(&i.node).map(|n| n.title.trim()).filter(|t| !t.is_empty()) {
                Some(name) => out.push(TreeNode { kids, ..TreeNode::leaf(Key::Board(i.id), name) }),
                None => out.extend(kids),
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }
}

/// 一个根"主地图"，下面是主地图上全部的白板（design/map.md R1：几块 Region 只是同一个根空间里的配色分组，树里不另起一层）；
/// 后面每张独立地图（`board::maps`，在架子上、不属于任何区域）各是一个根，里面的子白板挂在它下面。聊天目标、浮窗切换钮、目录页共用这一棵树。
/// skip：另外摆了的区域（本书专属）。
pub fn forest(snap: &Snapshot, skip: Option<Id>) -> Vec<TreeNode<Key>> {
    let frames = Frames::of(snap);
    let mut seen = HashSet::new();
    let mut regions: Vec<_> = snap.regions.values().filter(|r| r.page.is_none() && r.id != kb_domain::shelf::ID && Some(r.id) != skip).map(|r| r.id).collect();
    regions.sort();
    let mut kids: Vec<_> = regions.into_iter().flat_map(|r| frames.under(r, None, &mut seen)).collect();
    kids.sort_by(|a, b| a.name.cmp(&b.name));
    let mut roots = vec![TreeNode { kids, ..TreeNode::leaf(Key::Main, board::main_name(snap)) }];
    let mut maps: Vec<_> = board::maps(snap)
        .filter_map(|m| {
            let name = snap.nodes.get(&m.node)?.title.trim();
            let kids = frames.under(m.region, Some(m.id), &mut seen);
            Some(TreeNode { kids, ..TreeNode::leaf(Key::Board(m.id), if name.is_empty() { "未命名地图" } else { name }) })
        })
        .collect();
    maps.sort_by(|a, b| a.name.cmp(&b.name));
    roots.extend(maps);
    roots
}

/// 区域在界面上的名字：库里根区域叫 "main"（内部名），屏上一律写主地图此刻的名字（`board::main_name`）；别的原样。
pub fn shown<'a>(snap: &'a Snapshot, name: &'a str) -> &'a str {
    if name == "main" { board::main_name(snap) } else { name }
}

/// 整棵树：置顶（新演示 / 本书专属）、"最近"一组、`forest`。有最近时下面另起"全部白板"一组。
fn tree(snap: &Snapshot, main_name: &str, mode: Mode, book_title: Option<&str>, recent: &[Id]) -> Vec<TreeNode<Key>> {
    let main = snap.region_named(main_name).map(|r| r.id);
    let book = book_title.filter(|_| mode == Mode::Read).and_then(|t| snap.region_named(t)).map(|r| r.id).filter(|b| Some(*b) != main);
    let top = match mode {
        Mode::Demo => Some(TreeNode::leaf(Key::NewDemo, "新演示白板")),
        Mode::Read => {
            let kids = book.map(|r| Frames::of(snap).under(r, None, &mut HashSet::new())).unwrap_or_default();
            Some(TreeNode { kids, ..TreeNode::leaf(Key::Book, "本书专属白板") })
        }
        Mode::Move => None,
    };
    let rest = forest(snap, book);

    let mut roots: Vec<_> = top.into_iter().collect();
    // 最近：只写名字；树里有同名的才在右端淡字写所在位置。
    let all = tree_rows::visible(&rest, &HashSet::new());
    let shortcuts: Vec<_> = recent
        .iter()
        .filter_map(|id| all.iter().find(|r| r.key == Key::Board(*id)))
        .take(RECENT)
        .map(|r| {
            let twin = all.iter().filter(|o| o.name == r.name).count() > 1;
            let note = if twin { r.path.clone() } else { String::new() };
            TreeNode { repeat: true, note, ..TreeNode::leaf(r.key, r.name.clone()) }
        })
        .collect();
    if !shortcuts.is_empty() {
        roots.push(TreeNode::heading(Key::Heading(0), "最近"));
        roots.extend(shortcuts);
        roots.push(TreeNode::heading(Key::Heading(1), "全部白板"));
    }
    roots.extend(rest);
    roots
}

/// 树里的一项落在哪个空间（置顶项和小标题不是现成的白板）。
pub fn space_of(snap: &Snapshot, main_name: &str, key: Key) -> Option<board::Space> {
    match key {
        Key::NewDemo | Key::Book | Key::Heading(_) => None,
        Key::Main => snap.region_named(main_name).map(|r| board::Space::Root(r.id)),
        Key::Board(id) => board::space(snap, id).map(|(s, _)| s),
    }
}

/// 调用方记着的"当前白板"换成树里的键（演示板枢纽卡 id 换成它的框，主白板的区域 id 换成 Main）。
pub fn key_of(snap: &Snapshot, main_name: &str, choice: &Choice) -> Key {
    match choice {
        Choice::Book => Key::Book,
        Choice::NewDemo => Key::NewDemo,
        Choice::Main => Key::Main,
        Choice::Board { id, .. } => match board::space(snap, *id) {
            Some((board::Space::Root(r), name)) if name == main_name && r == *id => Key::Main,
            Some((board::Space::Frame { frame, .. }, _)) => Key::Board(frame),
            _ => Key::Board(*id),
        },
    }
}

pub struct BoardPicker {
    pop: TreePopup<Key>,
    /// 最近选过的白板 id（新的在前）。
    recent: Vec<Id>,
    previews: Previews,
    /// 开着时的树，按快照版本记住：几百块白板不每帧重排。打开时清掉重建。
    built: Option<(u64, Vec<TreeNode<Key>>)>,
}

impl BoardPicker {
    pub fn new(tag: &'static str) -> Self {
        Self { pop: TreePopup::new(tag, "搜索白板…", "没有匹配的白板"), recent: Vec::new(), previews: Previews::default(), built: None }
    }

    pub fn is_open(&self) -> bool {
        self.pop.is_open()
    }

    pub fn toggle(&mut self) {
        if self.pop.is_open() {
            self.close();
        } else {
            self.built = None;
            self.pop.open();
        }
    }

    pub fn close(&mut self) {
        self.pop.close();
    }

    pub fn remember(&mut self, id: Id) {
        self.recent.retain(|&x| x != id);
        self.recent.insert(0, id);
        self.recent.truncate(RECENT);
    }

    /// 截图用：当作已经打了这些字。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn set_query(&mut self, q: &str) {
        self.pop.set_query(q);
    }

    /// 预览还在后台画（要接着出帧）。
    pub fn busy(&self) -> bool {
        self.is_open() && self.previews.busy()
    }

    /// 画弹层（没开着什么也不做）。弹层居中、盖住整窗。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        d: f32,
        win: [f32; 2],
        pointer: Option<[f32; 2]>,
        snap: &Arc<Snapshot>,
        space: kb_scene::space::Config,
        mode: Mode,
        current: &Choice,
        book_title: Option<&str>,
        main_name: &str,
    ) {
        if !self.is_open() {
            return;
        }
        if self.built.as_ref().is_none_or(|(rev, _)| *rev != snap.rev) {
            self.built = Some((snap.rev, tree(snap, main_name, mode, book_title, &self.recent)));
        }
        let Some((_, roots)) = &self.built else { return };
        self.previews.poll();
        self.previews.set_space(space);
        let current = key_of(snap, main_name, current);
        let previews = &mut self.previews;
        let book = book_title.and_then(|t| snap.region_named(t)).map(|r| r.id);
        let margin = theme.ui_style("tree_preview", &[]).padding * d;
        let mut draw = |ui: &mut Ui, rect: Rect, key: &Key| {
            ui.surface(kb_ui::id::Id::new("tree_preview"), rect, "tree_preview");
            let at = if *key == Key::Book { book.map(board::Space::Root) } else { space_of(snap, main_name, *key) };
            let Some(at) = at else { return };
            let size = [rect[2] - rect[0], rect[3] - rect[1]];
            if let Some(art) = previews.space(snap, theme, at, size, margin, d as f64) {
                let mut prims = Vec::with_capacity(art.len() + 2);
                // 裁剪框按变换前的坐标算（画面原点在左上角）。
                prims.push(Prim::Layer { clip: [0.0, 0.0, size[0], size[1]], alpha: 1.0, transform: [1.0, 0.0, 0.0, 1.0, rect[0], rect[1]] });
                prims.extend(art.iter().cloned());
                prims.push(Prim::Unlayer);
                ui.prims(prims);
            }
        };
        let icon = |k: &Key| (*k == Key::NewDemo).then_some(Icon::Plus);
        self.pop.frame(ui, theme, d, win, roots, Some(&current), pointer, &icon, &mut draw);
        self.previews.sweep();
    }

    /// 返回选中的项（弹层随之收起）。
    pub fn handle(&mut self, events: &[Event]) -> Option<Choice> {
        let key = self.pop.handle(events)?;
        Some(match key {
            Key::NewDemo => Choice::NewDemo,
            Key::Book => Choice::Book,
            Key::Main => Choice::Main,
            Key::Heading(_) => return None,
            Key::Board(id) => {
                let rows = self.built.as_ref().map(|(_, roots)| tree_rows::visible(roots, &HashSet::new())).unwrap_or_default();
                let name = rows.into_iter().find(|r| r.key == key && !r.repeat).map(|r| r.name).unwrap_or_default();
                self.remember(id);
                Choice::Board { id, name }
            }
        })
    }

    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        self.pop.field(ctx, theme, dpr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kb_domain::{Node, Region, Status, demo};

    fn region(id: u128, name: &str) -> Region {
        Region { id: Id(id), name: name.into(), bounds: [0.0, 0.0, 1.0, 1.0], style: None, page: None }
    }

    fn board_node(id: u128, title: &str) -> Node {
        Node { id: Id(id), kind: board::KIND.into(), status: Status::Confirmed, title: title.into(), body: String::new(), aliases: vec![] }
    }

    #[test]
    fn regions_are_not_tree_levels() {
        let (main, other) = (region(1, "main"), region(2, "中国近代史"));
        let mut snap = Snapshot::default();
        snap.nodes.insert(Id(3), board_node(3, "中国近代史"));
        snap.instances.push(Instance { id: Id(4), node: Id(3), region: main.id, parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None });
        for r in [main, other] {
            snap.regions.insert(r.id, r);
        }
        let rows = tree_rows::visible(&tree(&snap, "main", Mode::Demo, None, &[]), &HashSet::new());
        let got: Vec<(Key, &str)> = rows.iter().filter(|r| r.name == "中国近代史").map(|r| (r.key, r.path.as_str())).collect();
        // Region 只是配色分组，树里不另起一层：只有主地图下那块白板。
        assert_eq!(got, [(Key::Board(Id(4)), "主地图")]);
    }

    #[test]
    fn unkept_ai_demo_frame_and_its_children_are_excluded_until_kept() {
        let main = region(1, "main");
        let mut snap = Snapshot::default();
        snap.regions.insert(main.id, main.clone());
        // 未保留的 AI 演示板（含子卡与子白板）
        snap.nodes.insert(Id(10), Node { id: Id(10), kind: demo::KIND.into(), status: Status::Confirmed, title: "演示草稿".into(), body: String::new(), aliases: vec![] });
        snap.nodes.insert(Id(11), Node { id: Id(11), kind: "note".into(), status: Status::Confirmed, title: "演示卡".into(), body: String::new(), aliases: vec![] });
        snap.nodes.insert(Id(12), board_node(12, "演示内子框"));
        snap.instances.push(Instance { id: Id(100), node: Id(10), region: main.id, parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None });
        snap.instances.push(Instance { id: Id(101), node: Id(11), region: main.id, parent: Some(Id(100)), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None });
        snap.instances.push(Instance { id: Id(102), node: Id(12), region: main.id, parent: Some(Id(100)), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None });
        // 已保留的普通子白板
        snap.nodes.insert(Id(20), board_node(20, "已保留白板"));
        snap.instances.push(Instance { id: Id(200), node: Id(20), region: main.id, parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None });

        let rows = tree_rows::visible(&forest(&snap, None), &HashSet::new());
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["主地图", "已保留白板"]);
    }

    #[test]
    fn independent_maps_are_roots_with_their_boards() {
        let main = region(1, "main");
        let mut snap = Snapshot::default();
        snap.regions.insert(main.id, main.clone());
        snap.regions.insert(kb_domain::shelf::ID, Region { id: kb_domain::shelf::ID, name: "shelf".into(), bounds: [0.0; 4], style: None, page: None });
        let hub = |id: u128, kind: &str, title: &str| Node { id: Id(id), kind: kind.into(), status: Status::Confirmed, title: title.into(), body: String::new(), aliases: vec![] };
        snap.nodes.insert(Id(30), hub(30, board::MAP, "新世界"));
        snap.nodes.insert(Id(31), board_node(31, "世界里的白板"));
        let at = |id: u128, node: u128, parent: Option<u128>| Instance { id: Id(id), node: Id(node), region: kb_domain::shelf::ID, parent: parent.map(Id), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None };
        snap.instances.push(at(300, 30, None));
        snap.instances.push(at(310, 31, Some(300)));
        let rows = tree_rows::visible(&forest(&snap, None), &HashSet::new());
        let got: Vec<(Key, &str)> = rows.iter().map(|r| (r.key, r.name.as_str())).collect();
        assert_eq!(got, [(Key::Main, "主地图"), (Key::Board(Id(300)), "新世界"), (Key::Board(Id(310)), "世界里的白板")]);
    }
}
