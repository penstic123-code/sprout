//! 白板上对选中物的操作（浮条"⋯"和右键菜单共用这一份清单和这一处执行）：连线、类型（点开列主题 `[float_bar] kinds`，选一个写 `patch kind`，选中的几张一次撤销；卡页脚的功能名也开同一张）、复制、锁定、闪卡、聚焦、树状图、播放、删除，卡多"打开"，区域和文件夹多"进入"；留白档（`Act::Pad`）只有浮条"⋯"里有。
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
    Enter,
    Connect,
    /// 开类型菜单。
    Kind,
    /// 菜单里点了 `[float_bar] kinds` 的第几个。
    SetKind(usize),
    Duplicate,
    Lock(bool),
    Flashcard(bool),
    Focus,
    Tree,
    /// 播放（play_view.rs）：框就播它里面的，卡播它所在的那块、从它开始。
    Play,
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
    let cards = sel.mode == Mode::Cards;
    let one_card = cards && sel.single.is_some();
    let all = [
        (one_card, item(Act::Connect, Icon::Link, "连线")),
        (cards, item(Act::Kind, Icon::Card, "类型")),
        (true, item(Act::Duplicate, Icon::Copy, "复制")),
        (true, if sel.locked { item(Act::Lock(false), Icon::Lock, "解锁") } else { item(Act::Lock(true), Icon::Lock, "锁定") }),
        (cards, if sel.flash { item(Act::Flashcard(false), Icon::Cards, "取消闪卡") } else { item(Act::Flashcard(true), Icon::Cards, "闪卡") }),
        (one_card, item(Act::Focus, Icon::Focus, "聚焦")),
        (one_card, item(Act::Tree, Icon::Tree, "树状图")),
        (sel.single.is_some(), item(Act::Play, Icon::Play, "播放")),
        (true, item(Act::Delete, Icon::Trash, "删除")),
    ];
    all.into_iter().filter(|(on, _)| *on).map(|(_, i)| i).collect()
}

/// 右键菜单：只放操作，卡多"打开"，区域和文件夹多"进入"（排在最前）。frame：指着的是框（区域 / 文件夹）。
pub fn menu(sel: &Sel, frame: bool) -> Vec<Item> {
    let head = match (sel.single, frame) {
        (Some(_), true) => Some(item(Act::Enter, Icon::Enter, "进入")),
        (Some(_), false) => Some(item(Act::Open, Icon::Pointer, "打开")),
        (None, _) => None,
    };
    head.into_iter().chain(more(sel)).collect()
}

impl BoardPage {
    /// P 键：只选中一个就播它（同"⋯ › 播放"），没选或选了好几个就播当前这块白板。
    pub fn play_selected(&mut self, cx: &mut Cx) {
        let single = self.gesture.selected.iter().next().copied().filter(|_| self.gesture.selected.len() == 1);
        self.start_play(cx, single);
    }

    /// 开始播放：inst 是里面放着东西的框就播它里面的、从第一张开始；是卡就播它所在的那块、从它开始；None 播当前空间。
    /// 顺序只看位置（play_order.rs），根空间也一样。
    pub fn start_play(&mut self, cx: &mut Cx, inst: Option<Id>) {
        let here = cx.live.as_ref().and_then(|l| l.stage.camera.here());
        let (frame, start) = match inst.and_then(|i| cx.snap.instance(i)) {
            Some(i) if cx.snap.instances.iter().any(|c| c.parent == Some(i.id)) => (Some(i.id), None),
            Some(i) => (i.parent, Some(i.id)),
            None => (here, None),
        };
        self.menu.close();
        self.play_view.open(cx.snap, cx.theme, frame, start);
    }

    /// 在 at 处开类型菜单：选中的卡现在都是同一个功能就勾它。
    pub fn open_kinds(&mut self, cx: &Cx, targets: Vec<Id>, single: Option<Id>, at: [f32; 2]) {
        let mut kinds = targets.iter().filter_map(|&i| cx.snap.instance(i)).filter_map(|i| cx.snap.nodes.get(&i.node)).map(|n| n.kind.as_str());
        let first = kinds.next();
        let current = first.filter(|f| kinds.all(|k| k == *f));
        self.menu.open_kinds(at, cx.theme, current, targets, single);
    }

    /// 做一件操作：落在 sel 选中的实例上（单张的操作取 sel.single）。
    pub fn act(&mut self, cx: &mut Cx, act: Act, targets: &[Id], single: Option<Id>) {
        let nodes: Vec<Id> = targets.iter().filter_map(|&i| cx.snap.instance(i)).map(|i| i.node).collect();
        match (act, single) {
            (Act::Open, Some(inst)) => self.open_card(cx, inst),
            (Act::Enter, Some(inst)) => self.fly_in(cx, inst),
            (Act::Connect, Some(inst)) => self.linking = Some(inst),
            (Act::Kind, _) => {
                if let Some(at) = cx.live.as_deref().and_then(|l| l.cursor) {
                    self.open_kinds(cx, targets.to_vec(), single, at.map(|v| v as f32));
                }
            }
            (Act::SetKind(k), _) => {
                // 一次 batch = 一次撤销；已经是这个功能的不写。
                let Some(kind) = cx.theme.float_bar.kinds.get(k) else { return };
                let step = |n: &Id| json!({ "name": "patch", "args": { "node": n, "kind": kind } });
                let steps: Vec<_> = nodes.iter().filter(|n| cx.snap.nodes.get(n).is_some_and(|x| x.kind != *kind)).map(step).collect();
                if !steps.is_empty() {
                    _ = cx.out.send(Request::Act("batch", json!({ "commands": steps })));
                }
            }
            (Act::Focus, _) => self.toggle_focus(cx),
            (Act::Play, single) => self.start_play(cx, single),
            (Act::Tree, _) => {
                // 树状图和聚焦不同时开（临时位置各排各的，不做同步）。
                self.spot.exit();
                self.tree.toggle();
            }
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
            (Act::Flashcard(on), _) => _ = cx.out.send(Request::Act("flashcard", json!({ "nodes": nodes, "on": on }))),
            (Act::Delete, _) => {
                self.gesture.selected.clear();
                self.drop_targets();
                _ = cx.out.send(Request::Act("delete", json!({ "instances": targets })));
            }
            _ => {}
        }
    }
}
