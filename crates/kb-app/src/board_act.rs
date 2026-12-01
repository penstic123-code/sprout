//! 白板上对选中物的操作（浮条"⋯"和右键菜单的清单和这一处执行）。右键 = "⋯" 的常用项加上不常用的（主人 2026-12-01 改：两处都有删除）：
//! "⋯"放常用的（复制、闪卡，单选再加连线、改名、移到…，删除；留白档 `Act::Pad` 只在这里），右键后面再加浮窗、移成地图、锁定、看相关、播放、叠着时的放到底层。
//! 打开是双击，从连接点拖也能连线，不进菜单。清单只看选区（`Sel`）：区域没有闪卡，看相关只给单张卡。删除和移到…弹"已…　撤销"条（notice.rs）。删卡连线一起删、删区域卡留下，在命令 `delete` 里（kb-command）。

use kb_domain::Id;
use kb_ui::Icon;
use serde_json::json;

use crate::{
    board_page::BoardPage,
    float_bar::select::{Mode, Sel},
    ops::Request,
    page::Cx,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// 在小窗中对照查看这张卡或这块区域（design/map.md 第 7 节）。
    OpenWindow,
    /// 手动把区域移成单独的地图（design/map.md 第 9 节，AI 绝不主动建议）。
    ToMap,
    Duplicate,
    Lock(bool),
    Flashcard(bool),
    Focus,
    /// 播放（play_view.rs）：框就播它里面的，卡播它所在的那块、从它开始。
    Play,
    /// 放到底层（只改层次，位置不动；design/map.md R5）。
    ToBottom,
    /// 连线：叫出搜索挑第二张卡（同卡背面的"添加连接"，search.rs `show_connect`）。
    Connect,
    /// 子白板改名（就地改，同双击区域名）。
    Rename,
    /// 移到另一块白板（白板选择器挑，gather 命令）。
    MoveTo,
    Delete,
    /// 框的留白档（浮条"⋯"里的"留白"，右键菜单没有）：None = 标准。
    Pad(Option<u8>),
}

pub struct Item {
    pub act: Act,
    pub icon: Icon,
    pub label: &'static str,
}

const fn item(act: Act, icon: Icon, label: &'static str) -> Item {
    Item { act, icon, label }
}

/// 两处清单的共同部分（顺序就是屏上顺序）：常用的在前，单选才有的（连线、改名、移到…）在中间，删除在最后由调用方补。
fn common(sel: &Sel) -> Vec<(bool, Item)> {
    let cards = sel.mode == Mode::Cards;
    let one = sel.single.is_some() && sel.mode != Mode::Portal;
    vec![
        (sel.mode != Mode::Portal, item(Act::Duplicate, Icon::Copy, "复制")),
        (cards, if sel.flash { item(Act::Flashcard(false), Icon::Cards, "取消闪卡") } else { item(Act::Flashcard(true), Icon::Cards, "闪卡") }),
        (one && cards, item(Act::Connect, Icon::Link, "连线")),
        (one && sel.mode == Mode::Frames, item(Act::Rename, Icon::Pencil, "改名")),
        (one, item(Act::MoveTo, Icon::FolderMove, "移到…")),
    ]
}

fn keep(all: Vec<(bool, Item)>) -> Vec<Item> {
    all.into_iter().filter(|(on, _)| *on).map(|(_, i)| i).collect()
}

/// "⋯" 里放的常用操作（删除在最后）。
pub fn more(sel: &Sel) -> Vec<Item> {
    let mut all = common(sel);
    all.push((true, item(Act::Delete, Icon::Trash, "删除")));
    keep(all)
}

/// 右键菜单：常用的加上不常用的（浮窗、移成地图、锁定、看相关、播放、叠着时的放到底层），删除在最后；传送门只有删除可做。
pub fn menu(sel: &Sel) -> Vec<Item> {
    let one_card = sel.mode == Mode::Cards && sel.single.is_some();
    let one_frame = sel.mode == Mode::Frames && sel.single.is_some();
    let single = sel.single.is_some() && sel.mode != Mode::Portal;
    let mut all = common(sel);
    if sel.mode != Mode::Portal {
        all.extend([
            (single, item(Act::OpenWindow, Icon::Expand, "浮窗")),
            (one_frame, item(Act::ToMap, Icon::Board, "移成单独的地图")),
            (true, if sel.locked { item(Act::Lock(false), Icon::Lock, "解锁") } else { item(Act::Lock(true), Icon::Lock, "锁定") }),
            (one_card, item(Act::Focus, Icon::Focus, "看相关")),
            (single, item(Act::Play, Icon::Play, "播放")),
            (sel.overlaps, item(Act::ToBottom, Icon::ChevronDown, "放到底层")),
        ]);
    }
    all.push((true, item(Act::Delete, Icon::Trash, "删除")));
    keep(all)
}

impl BoardPage {
    /// P 键：只选中一个就播它（同右键"播放"），没选或选了好几个就播当前这块白板。
    pub fn play_selected(&mut self, cx: &mut Cx) {
        let single = self.gesture.sel.single();
        self.start_play(cx, single);
    }

    /// 开始播放：inst 是里面放着东西的框就播它里面的、从第一张开始；是卡就播它所在的那块、从它开始；None 播当前空间。
    /// 都没指就播眼前这块（位置栏最里面那个框，不在框里是根空间）。顺序只看位置（play_order.rs），根空间也一样。
    pub fn start_play(&mut self, cx: &mut Cx, inst: Option<Id>) {
        let here = self.place.last().copied();
        let (frame, start) = match inst.and_then(|i| cx.snap.instance(i)) {
            Some(i) if kb_domain::board::is_frame(cx.snap, i) => (Some(i.id), None),
            Some(i) => (i.parent, Some(i.id)),
            None => (here, None),
        };
        self.menu.close();
        self.play_view.open(cx.snap, cx.theme, frame, start);
    }

    /// 做一件操作：落在 sel 选中的实例上（单张的操作取 sel.single）。
    pub fn act(&mut self, cx: &mut Cx, act: Act, targets: &[Id], single: Option<Id>) {
        let nodes: Vec<Id> = targets.iter().filter_map(|&i| cx.snap.instance(i)).map(|i| i.node).collect();
        match (act, single) {
            (Act::OpenWindow, Some(inst)) => self.open_in_window(cx, inst),
            (Act::ToMap, Some(inst)) => {
                self.gesture.sel.clear();
                self.drop_targets();
                _ = cx.out.send(Request::Act("map", json!({ "frame": inst, "out": true })));
            }
            (Act::Connect, Some(inst)) => {
                if let Some(i) = cx.snap.instance(inst) {
                    self.search.show_connect(i.node);
                }
            }
            (Act::Rename, Some(inst)) => self.start_rename(cx, inst),
            (Act::MoveTo, Some(_)) => {
                self.moving = targets.to_vec();
                self.portal_picker.toggle();
            }
            (Act::Focus, _) => self.toggle_focus(cx),
            (Act::Play, single) => self.start_play(cx, single),
            (Act::Duplicate, _) => {
                let off = cx.theme.float_bar.dup_offset;
                _ = cx.out.send(Request::Act("duplicate", json!({ "instances": targets, "offset": [off, off] })));
            }
            (Act::Lock(on), _) => _ = cx.out.send(Request::Act("lock", json!({ "nodes": nodes, "on": on }))),
            (Act::Pad(tier), _) => _ = cx.out.send(Request::Act("set_pad", json!({ "targets": targets, "tier": tier }))),
            (Act::ToBottom, _) => _ = cx.out.send(Request::Act("to_bottom", json!({ "targets": targets }))),
            (Act::Flashcard(on), _) => _ = cx.out.send(Request::Act("flashcard", json!({ "nodes": nodes, "on": on }))),
            (Act::Delete, _) => {
                self.gesture.sel.clear();
                self.drop_targets();
                if cx.out.send(Request::Act("delete", json!({ "instances": targets }))) {
                    cx.nav.notice.show("已删除", true);
                }
            }
            _ => {}
        }
    }

    /// 在浮动小窗中打开选中的卡片或区域（design/map.md 第 7 节）。
    pub fn open_in_window(&mut self, cx: &mut Cx, inst: Id) {
        let Some(i) = cx.snap.instance(inst) else { return };
        let node = cx.snap.nodes.get(&i.node);
        if kb_domain::board::is_frame(cx.snap, i) {
            if crate::float_window::is_demo_board(cx.snap, inst) {
                self.float_windows.open_demo(Some(inst));
            } else {
                let title = cx.theme.shown_title(node.map_or("", |n| &n.title)).0.to_string();
                self.float_windows.open_board(inst, title);
            }
        } else {
            self.float_windows.open_card(i.node, Some(inst));
        }
        if let Some(l) = cx.live.as_deref() {
            l.window.request_redraw();
        }
    }
}
