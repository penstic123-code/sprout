//! 白板上对选中物的操作（浮条"⋯"和右键菜单共用这一份清单和这一处执行）：连线、类型（点开列主题 `[float_bar] kinds`，选一个写 `patch kind`，选中的几张一次撤销；卡页脚的功能名也开同一张）、复制、锁定、闪卡、聚焦、树状图、播放、放到最底下、删除，卡多"打开"；留白档（`Act::Pad`）只有浮条"⋯"里有。
//! 清单只看选区（`Sel`）：区域没有连线和闪卡，连线和聚焦只给单张卡。删卡连线一起删、删区域卡留下，在命令 `delete` 里（kb-command）。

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
    Open,
    /// 在小窗中对照查看这张卡或这块区域（design/map.md 第 7 节）。
    OpenWindow,
    /// 手动把区域移成单独的地图（design/map.md 第 9 节，AI 绝不主动建议）。
    ToMap,
    Connect,
    Duplicate,
    Lock(bool),
    Flashcard(bool),
    Focus,
    /// 播放（play_view.rs）：框就播它里面的，卡播它所在的那块、从它开始。
    Play,
    /// 放到最底下（只改层次，位置不动；design/map.md R5）。
    ToBottom,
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

/// "⋯" 里放的操作（顺序就是屏上顺序，删除在最后）。
pub fn more(sel: &Sel) -> Vec<Item> {
    if sel.mode == Mode::Portal {
        return vec![item(Act::Delete, Icon::Trash, "删除")];
    }
    let cards = sel.mode == Mode::Cards;
    let one_card = cards && sel.single.is_some();
    let one_frame = sel.mode == Mode::Frames && sel.single.is_some();
    let all = [
        (sel.single.is_some(), item(Act::OpenWindow, Icon::Expand, "在小窗打开")),
        (one_frame, item(Act::ToMap, Icon::Board, "移成单独的地图")),
        (sel.single.is_some(), item(Act::Connect, Icon::Link, "连线")),
        (true, item(Act::Duplicate, Icon::Copy, "复制")),
        (true, if sel.locked { item(Act::Lock(false), Icon::Lock, "解锁") } else { item(Act::Lock(true), Icon::Lock, "锁定") }),
        (cards, if sel.flash { item(Act::Flashcard(false), Icon::Cards, "取消闪卡") } else { item(Act::Flashcard(true), Icon::Cards, "闪卡") }),
        (one_card, item(Act::Focus, Icon::Focus, "聚焦")),
        (sel.single.is_some(), item(Act::Play, Icon::Play, "播放")),
        (true, item(Act::ToBottom, Icon::ChevronDown, "放到最底下")),
        (true, item(Act::Delete, Icon::Trash, "删除")),
    ];
    all.into_iter().filter(|(on, _)| *on).map(|(_, i)| i).collect()
}

/// 右键菜单：只放操作，卡多"打开"（排在最前）。frame：指着的是框（区域 / 文件夹），去看它是点名字、双击空地。
pub fn menu(sel: &Sel, frame: bool) -> Vec<Item> {
    let head = (sel.single.is_some() && !frame).then(|| item(Act::Open, Icon::Pointer, "打开"));
    head.into_iter().chain(more(sel)).collect()
}

impl BoardPage {
    /// P 键：只选中一个就播它（同"⋯ › 播放"），没选或选了好几个就播当前这块白板。
    pub fn play_selected(&mut self, cx: &mut Cx) {
        let single = self.gesture.selected.iter().next().copied().filter(|_| self.gesture.selected.len() == 1);
        self.start_play(cx, single);
    }

    /// 开始播放：inst 是里面放着东西的框就播它里面的、从第一张开始；是卡就播它所在的那块、从它开始；None 播当前空间。
    /// 都没指就播眼前这块（位置栏最里面那个框，不在框里是根空间）。顺序只看位置（play_order.rs），根空间也一样。
    pub fn start_play(&mut self, cx: &mut Cx, inst: Option<Id>) {
        let here = self.place.last().copied();
        let (frame, start) = match inst.and_then(|i| cx.snap.instance(i)) {
            Some(i) if cx.snap.instances.iter().any(|c| c.parent == Some(i.id)) => (Some(i.id), None),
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
            (Act::Open, Some(inst)) => self.open_card(cx, inst),
            (Act::OpenWindow, Some(inst)) => self.open_in_window(cx, inst),
            (Act::ToMap, Some(inst)) => {
                self.gesture.selected.clear();
                self.drop_targets();
                _ = cx.out.send(Request::Act("map", json!({ "frame": inst, "out": true })));
            }
            (Act::Connect, Some(inst)) => self.linking = Some(inst),
            (Act::Focus, _) => self.toggle_focus(cx),
            (Act::Play, single) => self.start_play(cx, single),
            (Act::Duplicate, _) => {
                let off = cx.theme.float_bar.dup_offset;
                _ = cx.out.send(Request::Act("duplicate", json!({ "instances": targets, "offset": [off, off] })));
            }
            (Act::Lock(on), _) => {
                // 锁定写属性 locked: true，解锁是删掉这个属性（不留 locked: false）。
                let step = |n: &Id| json!({ "name": "set_property", "args": if on { json!({ "node": n, "key": kb_domain::prop::LOCKED, "value": "true" }) } else { json!({ "node": n, "key": kb_domain::prop::LOCKED }) } });
                _ = cx.out.send(Request::Act("batch", json!({ "commands": nodes.iter().map(step).collect::<Vec<_>>() })));
            }
            (Act::Pad(tier), _) => {
                // style 命令写整份覆盖（样式文本 + 留白档）：样式原样带上，只换档。
                let step = |i: &kb_domain::Instance| json!({ "name": "style", "args": { "target": i.id, "style": i.style, "pad": tier } });
                let steps: Vec<_> = targets.iter().filter_map(|&i| cx.snap.instance(i)).filter(|i| i.pad != tier).map(step).collect();
                if !steps.is_empty() {
                    _ = cx.out.send(Request::Act("batch", json!({ "commands": steps })));
                }
            }
            (Act::ToBottom, _) => {
                // 从上往下一张张放到最底下：一起选的几张彼此的上下顺序不变；位置原样，只写 z。
                let mut picked: Vec<&kb_domain::Instance> = targets.iter().filter_map(|&i| cx.snap.instance(i)).collect();
                picked.sort_unstable_by(|a, b| kb_domain::layer_cmp(b.layer(), a.layer()));
                let steps: Vec<_> = picked.iter().map(|i| json!({ "name": "move", "args": { "instance": i.id, "pos": i.pos, "z": "bottom" } })).collect();
                _ = cx.out.send(Request::Act("batch", json!({ "commands": steps })));
            }
            (Act::Flashcard(on), _) => _ = cx.out.send(Request::Act("flashcard", json!({ "nodes": nodes, "on": on }))),
            (Act::Delete, _) => {
                self.gesture.selected.clear();
                self.drop_targets();
                _ = cx.out.send(Request::Act("delete", json!({ "instances": targets })));
            }
            _ => {}
        }
    }

    /// 在浮动小窗中打开选中的卡片或区域（design/map.md 第 7 节）。
    pub fn open_in_window(&mut self, cx: &mut Cx, inst: Id) {
        let Some(i) = cx.snap.instance(inst) else { return };
        let node = cx.snap.nodes.get(&i.node);
        let is_frame = node.is_some_and(kb_domain::board::is_board)
            || cx.snap.instances.iter().any(|c| c.parent == Some(inst));
        if is_frame {
            if crate::float_window::is_demo_board(cx.snap, inst) {
                self.float_windows.open_demo(Some(inst));
            } else {
                let title = node.map(|n| n.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| "白板".into());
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
