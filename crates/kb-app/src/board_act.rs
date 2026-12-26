//! 白板上对选中物的操作（浮条"⋯"和右键菜单的清单和这一处执行）。右键 = "⋯" 的常用项加上不常用的（主人 2026-12-01 改：两处都有删除）：
//! "⋯"放常用的（复制、闪卡，单选再加改名、移到…，删除），右键后面再加浮窗、移成地图、锁定、看相关、区域的播放、叠着时的放到底层。
//! 打开是双击，从连接点拖或卡背面的"添加连接"都能连线，不进菜单。清单只看选区（`Sel`）：区域没有闪卡，看相关只给单张卡，右键播放只给区域（卡按 P 键）。删除和移到…弹"已…　撤销"条（notice.rs）。删卡连线一起删、删区域卡留下，在命令 `delete` 里（kb-command）。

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
    /// 打开选中的卡或子白板（同双击 / 回车）。
    Open,
    /// 在小窗中对照查看这张卡或这块区域（design/map.md 第 7 节）。
    OpenWindow,
    /// 手动把区域移成单独的地图（design/map.md 第 9 节，AI 绝不主动建议）。
    ToMap,
    /// 复制选中项到剪贴板（不立即建新卡；同时写纯文本到系统剪贴板，白板内按 Ctrl+V 或右键粘贴才生成副本）。
    Copy,
    /// 粘贴（白板内粘贴已复制的卡片/区域，或外部剪贴板的图片/文件/文字）。
    Paste,
    NewHere,
    FrameHere,
    ResetZoom,
    Lock(bool),
    Flashcard(bool),
    Focus,
    /// 播放（play_view.rs）：框就播它里面的，卡播它所在的那块、从它开始。
    Play,
    /// 放到底层（只改层次，位置不动；design/map.md R5）。
    ToBottom,
    /// 子白板改名（就地改，同双击区域名）。
    Rename,
    /// 移到另一块白板（白板选择器挑，gather 命令）。
    MoveTo,
    /// 多选排成网格 / 导图（arrange 命令，kb-layout formation）。
    ArrangeGrid,
    ArrangeTree,
    ArrangeTopics,
    /// 选中物存为高清图片。
    ExportPng,
    Delete,
}

pub struct Item {
    pub act: Act,
    pub icon: Icon,
    pub label: &'static str,
}

const fn item(act: Act, icon: Icon, label: &'static str) -> Item {
    Item { act, icon, label }
}

fn keep(all: Vec<(bool, Item)>) -> Vec<Item> {
    all.into_iter().filter(|(on, _)| *on).map(|(_, i)| i).collect()
}

fn flash_item(sel: &Sel) -> Item {
    if sel.flash { item(Act::Flashcard(false), Icon::Cards, "取消闪卡") } else { item(Act::Flashcard(true), Icon::Cards, "闪卡") }
}

/// 白板已复制的实例（等用户按 Ctrl+V 或右键「粘贴」时才真正生成副本，同时记录文字或图片剪贴板标识以便判断是否已被外部复制覆盖）。
pub struct Copied {
    pub instances: Vec<Id>,
    pub text: String,
    pub text_sequence: u64,
    pub image: Option<crate::paste::ImageStamp>,
    pub pastes: u32,
}

/// 把选中的白板实例拼成可粘贴到外部软件的纯文本（已选中祖先时跳过子项防重复）。
pub(crate) fn copy_text_of(snap: &kb_domain::Snapshot, targets: &[Id]) -> String {
    let is_under = |id: Id| {
        let mut up = snap.instance(id).and_then(|i| i.parent);
        while let Some(p) = up {
            if targets.contains(&p) {
                return true;
            }
            up = snap.instance(p).and_then(|i| i.parent);
        }
        false
    };
    let mut parts = Vec::new();
    for &id in targets {
        if is_under(id) {
            continue;
        }
        let Some(node) = snap.instance(id).and_then(|i| snap.nodes.get(&i.node)) else { continue };
        let title = node.title.trim();
        let body = node.body.trim();
        match (title.is_empty(), body.is_empty()) {
            (false, false) if node.kind == "note" && kb_scene::content::pasted_title_repeats(title, body) => parts.push(body.to_string()),
            (false, false) => parts.push(format!("{title}\n{body}")),
            (false, true) => parts.push(title.to_string()),
            (true, false) => parts.push(body.to_string()),
            (true, true) => {}
        }
    }
    parts.join("\n\n")
}

/// 空白处右键菜单：即使没有复制过卡片，也可以粘贴外部内容或在这里新建。
pub fn blank_menu() -> Vec<Item> {
    vec![
        item(Act::Paste, Icon::Copy, "粘贴"),
        item(Act::NewHere, Icon::Plus, "新建卡片"),
        item(Act::FrameHere, Icon::Board, "新建子白板"),
        item(Act::ResetZoom, Icon::Search, "恢复到 100%"),
    ]
}

/// "⋯" 里放的常用操作（编辑 → 排列/搬移/导出 → 删除在最后）。
pub fn more(sel: &Sel) -> Vec<Item> {
    let cards = sel.mode == Mode::Cards;
    let non_portal = sel.mode != Mode::Portal;
    let has = non_portal && !sel.targets.is_empty();
    let one_frame = sel.mode == Mode::Frames && sel.single.is_some();
    let multi = sel.single.is_none() && sel.targets.len() >= 2 && non_portal;
    keep(vec![
        (has, item(Act::Copy, Icon::Copy, "复制")),
        (cards && has, flash_item(sel)),
        (multi, item(Act::ArrangeGrid, Icon::Board, "排成网格")),
        (multi, item(Act::ArrangeTree, Icon::Tree, "排成导图")),
        (multi || one_frame, item(Act::ArrangeTopics, Icon::Board, "按主题紧凑排列")),
        (one_frame, item(Act::Rename, Icon::Pencil, "改名")),
        (has, item(Act::MoveTo, Icon::FolderMove, "移到…")),
        (has, item(Act::ExportPng, Icon::SaveImage, "存为图片")),
        (true, item(Act::Delete, Icon::Trash, "删除")),
    ])
}

/// 右键菜单：打开/查看 → 编辑/属性 → 排布/搬移/导出 → 删除在最后；传送门只有删除可做。
pub fn menu(sel: &Sel) -> Vec<Item> {
    let cards = sel.mode == Mode::Cards;
    let non_portal = sel.mode != Mode::Portal;
    let has = non_portal && !sel.targets.is_empty();
    let one_card = cards && sel.single.is_some();
    let one_frame = sel.mode == Mode::Frames && sel.single.is_some();
    let single = sel.single.is_some() && non_portal;
    let multi = sel.single.is_none() && sel.targets.len() >= 2 && non_portal;
    let mut all = Vec::new();
    if non_portal {
        let lock = if sel.locked { item(Act::Lock(false), Icon::Lock, "解锁") } else { item(Act::Lock(true), Icon::Lock, "锁定") };
        all.extend([
            (single, item(Act::Open, Icon::Expand, "打开")),
            (one_frame, item(Act::OpenWindow, Icon::Half, "并排小窗")),
            (one_frame, item(Act::Play, Icon::Play, "播放")),
            (one_card, item(Act::Focus, Icon::Focus, "看相关")),
            (one_frame, item(Act::Rename, Icon::Pencil, "改名")),
            (has, item(Act::Copy, Icon::Copy, "复制")),
            (cards && has, flash_item(sel)),
            (has, lock),
            (multi, item(Act::ArrangeGrid, Icon::Board, "排成网格")),
            (multi, item(Act::ArrangeTree, Icon::Tree, "排成导图")),
            (multi || one_frame, item(Act::ArrangeTopics, Icon::Board, "按主题紧凑排列")),
            (has, item(Act::MoveTo, Icon::FolderMove, "移到…")),
            (one_frame, item(Act::ToMap, Icon::Board, "独立为新地图")),
            (sel.overlaps, item(Act::ToBottom, Icon::ChevronDown, "放到底层")),
            (has, item(Act::ExportPng, Icon::SaveImage, "存为图片")),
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
            (Act::Open, Some(inst)) => {
                self.menu.close();
                if cx.live.as_ref().is_some_and(|l| l.stage.board.is_frame(inst)) {
                    self.fit(cx, inst);
                } else {
                    self.open_card(cx, inst);
                }
            }
            (Act::OpenWindow, Some(inst)) => self.open_in_window(cx, inst),
            (Act::ToMap, Some(inst)) => {
                self.gesture.sel.clear();
                self.menu.close();
                _ = cx.out.send(Request::act("map", json!({ "frame": inst, "out": true })));
            }
            (Act::Rename, Some(inst)) => self.start_rename(cx, inst),
            (Act::MoveTo, _) if !targets.is_empty() => {
                self.moving = targets.to_vec();
                self.portal_picker.toggle();
            }
            (Act::Focus, _) => self.toggle_focus(cx),
            (Act::Play, single) => self.start_play(cx, single),
            (Act::Copy, _) => self.copy_instances(cx, targets),
            (Act::Paste, _) => {
                let pos = cx.live.as_ref().map(|l| l.stage.view.to_world(self.menu.anchor()));
                self.paste_at(cx, pos);
            }
            (Act::ResetZoom, _) => self.reset_zoom(cx),
            (Act::NewHere | Act::FrameHere, _) => {
                let Some(l) = cx.live.as_ref() else { return };
                let pos = l.stage.view.to_world(self.menu.anchor());
                self.gesture.sel.clear();
                if act == Act::NewHere {
                    self.create_at(cx, pos, None, self.toolbar.card_style(cx.theme));
                } else {
                    self.create_board_at(cx, pos);
                }
            }
            (Act::Lock(on), _) => _ = cx.out.send(Request::act("lock", json!({ "nodes": nodes, "on": on }))),
            (Act::ToBottom, _) => _ = cx.out.send(Request::act("to_bottom", json!({ "targets": targets }))),
            (Act::Flashcard(on), _) => _ = cx.out.send(Request::act("flashcard", json!({ "nodes": nodes, "on": on }))),
            (Act::ArrangeGrid, _) => {
                self.menu.close();
                if cx.out.send(Request::act("arrange", json!({ "instances": targets, "layout": "grid" }))).is_some() {
                    cx.nav.notice.show("已排成网格", true);
                }
            }
            (Act::ArrangeTopics, _) => {
                self.menu.close();
                let args = if let Some(frame) = single {
                    let Some(inst) = cx.snap.instance(frame) else { return };
                    json!({ "region": inst.region, "space": frame, "layout": "topics" })
                } else {
                    json!({ "instances": targets, "layout": "topics" })
                };
                if cx.out.send(Request::act("arrange", args)).is_some() {
                    cx.nav.notice.show("按主题紧凑排列", true);
                }
            }
            (Act::ArrangeTree, _) => {
                self.menu.close();
                if cx.out.send(Request::act("arrange", json!({ "instances": targets, "layout": "tree" }))).is_some() {
                    cx.nav.notice.show("已排成导图", true);
                }
            }
            (Act::ExportPng, _) => {
                self.menu.close();
                let set: std::collections::HashSet<Id> = targets.iter().copied().collect();
                if let Some(l) = cx.live.as_deref_mut() {
                    let here = l.stage.camera.here();
                    let now = l.start.elapsed().as_secs_f64();
                    let root = l.surface.root.clone();
                    let view = l.stage.view;
                    if let Some((list, size)) = l.stage.board.export_selection(cx.snap, &view, here, cx.theme, &set, now) {
                        self.stroke_save.start_board(list, size, root);
                        l.window.request_redraw();
                    }
                }
            }
            (Act::Delete, _) => {
                self.gesture.sel.clear();
                self.menu.close();
                if cx.out.send(Request::act("delete", json!({ "instances": targets }))).is_some() {
                    cx.nav.notice.show("已删除", true);
                }
            }
            _ => {}
        }
    }

    /// 在浮动小窗中打开选中的卡片或区域（design/map.md 第 7 节）。
    pub fn open_in_window(&mut self, cx: &mut Cx, inst: Id) {
        let Some(i) = cx.snap.instance(inst) else { return };
        if kb_domain::board::is_frame(cx.snap, i) {
            self.float_windows.open_frame(cx.snap, inst);
        } else {
            self.float_windows.open_card(i.node, Some(inst));
        }
        if let Some(l) = cx.live.as_deref() {
            l.window.request_redraw();
        }
    }

    /// Ctrl+C：复制当前白板选中的卡片 / 区域（同右键「复制」）。
    pub fn copy_selected(&mut self, cx: &mut Cx) {
        let mut ids: Vec<Id> = self.gesture.sel.cards().iter().copied().collect();
        ids.sort();
        self.copy_instances(cx, &ids);
    }

    /// 把指定白板实例记进剪贴板，单张照片写图片，其余写文字（不立即创建副本）。
    pub fn copy_instances(&mut self, cx: &mut Cx, targets: &[Id]) {
        let live: Vec<Id> = targets
            .iter()
            .copied()
            .filter(|&id| {
                cx.snap
                    .instance(id)
                    .and_then(|i| cx.snap.nodes.get(&i.node))
                    .is_some_and(|n| n.kind != kb_domain::portal::KIND)
            })
            .collect();
        if live.is_empty() {
            return;
        }
        let text = copy_text_of(cx.snap, &live);
        self.menu.close();
        self.copied = None;
        if let [id] = live.as_slice()
            && let Some(node) = cx.snap.instance(*id).and_then(|i| cx.snap.nodes.get(&i.node))
            && (node.kind == kb_domain::media::Media::Image.kind()
                || (node.body.trim().starts_with("![") && kb_domain::markdown::parse(&node.body).len() == 1
                    && matches!(kb_domain::media::first(&node.body), Some((_, kb_domain::media::Media::Image)))))
        {
            let Some((path, kb_domain::media::Media::Image)) = kb_domain::media::first(&node.body) else {
                cx.nav.notice.show("找不到图片，未复制", false);
                return;
            };
            let stamp = crate::paste::ImageStamp::default();
            if cx.out.send(Request::CopyPhoto(path, stamp.clone(), crate::paste::ImageIntent::begin())).is_none() {
                cx.nav.notice.show("无法复制图片", false);
                return;
            }
            self.copied = Some(Copied { instances: live, text, text_sequence: 0, image: Some(stamp), pastes: 0 });
            return;
        }
        if !text.is_empty() && !crate::paste::copy_text(&text) {
            cx.nav.notice.show("无法写入剪贴板，请重试", false);
            return;
        }
        self.copied = Some(Copied { instances: live, text, text_sequence: crate::paste::sequence(), image: None, pastes: 0 });
        cx.nav.notice.show("已复制", false);
    }

    /// 白板 Ctrl+V 或空白处右键「粘贴」：系统剪贴板未被外部覆盖时粘贴已复制的卡片/区域，否则走外部剪贴板粘贴。
    pub fn paste_board(&mut self, cx: &mut Cx) {
        self.paste_at(cx, None);
    }

    fn paste_at(&mut self, cx: &mut Cx, pos: Option<[f64; 2]>) {
        self.menu.close();
        if let Some(copied) = self.copied.as_mut() {
            let live: Vec<Id> = copied.instances.iter().copied().filter(|&id| cx.snap.instance(id).is_some()).collect();
            if !live.is_empty() && let Some(stamp) = &copied.image {
                copied.pastes = copied.pastes.saturating_add(1);
                let off = cx.theme.float_bar.dup_offset * f64::from(copied.pastes);
                _ = cx.out.send(Request::PastePhoto(stamp.clone(), live, off, pos));
                return;
            }
            if !live.is_empty() && crate::paste::matches_text(&copied.text, copied.text_sequence) {
                copied.pastes = copied.pastes.saturating_add(1);
                let off = cx.theme.float_bar.dup_offset * f64::from(copied.pastes);
                _ = cx.out.send(Request::act("duplicate", json!({ "instances": live, "offset": [off, off] })));
                return;
            }
        }
        _ = cx.out.send(Request::Paste(pos));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sel(mode: Mode, count: usize) -> Sel {
        let mut s = Sel::default();
        s.mode = mode;
        s.targets = (1..=count).map(|k| Id(k as u128)).collect();
        s.single = (count == 1).then_some(Id(1));
        s
    }

    #[test]
    fn arrange_items_only_appear_for_multi_non_portal_selection() {
        let has_arrange = |items: &[Item]| items.iter().any(|it| matches!(it.act, Act::ArrangeGrid | Act::ArrangeTree));
        assert!(!has_arrange(&more(&sel(Mode::Cards, 0))));
        assert!(!has_arrange(&more(&sel(Mode::Cards, 1))));
        assert!(!has_arrange(&menu(&sel(Mode::Cards, 1))));
        assert!(!has_arrange(&more(&sel(Mode::Frames, 1))));
        assert!(!has_arrange(&more(&sel(Mode::Portal, 2))));
        assert!(!has_arrange(&menu(&sel(Mode::Portal, 2))));
        for s in [sel(Mode::Cards, 2), sel(Mode::Frames, 2), sel(Mode::Mixed, 2)] {
            assert!(more(&s).iter().any(|it| it.act == Act::ArrangeGrid));
            assert!(more(&s).iter().any(|it| it.act == Act::ArrangeTree));
            assert!(menu(&s).iter().any(|it| it.act == Act::ArrangeGrid));
            assert!(menu(&s).iter().any(|it| it.act == Act::ArrangeTree));
        }
    }

    #[test]
    fn context_menu_order_harmonized_and_export_available() {
        let single_card = sel(Mode::Cards, 1);
        let m = menu(&single_card);
        assert_eq!(m.first().map(|it| it.act), Some(Act::Open));
        assert_eq!(m.last().map(|it| it.act), Some(Act::Delete));
        let open_pos = m.iter().position(|it| it.act == Act::Open).unwrap();
        assert!(!m.iter().any(|it| it.act == Act::OpenWindow));
        let copy_pos = m.iter().position(|it| it.act == Act::Copy).unwrap();
        let move_pos = m.iter().position(|it| it.act == Act::MoveTo).unwrap();
        let export_pos = m.iter().position(|it| it.act == Act::ExportPng).unwrap();
        assert!(open_pos < copy_pos && copy_pos < move_pos && move_pos < export_pos);
        assert!(!more(&single_card).iter().any(|it| it.act == Act::Open));
        assert!(more(&single_card).iter().any(|it| it.act == Act::ExportPng));

        let single_frame = sel(Mode::Frames, 1);
        let mf = menu(&single_frame);
        let win_pos = mf.iter().position(|it| it.act == Act::OpenWindow).unwrap();
        assert_eq!(mf[win_pos].label, "并排小窗");
        let map_pos = mf.iter().position(|it| it.act == Act::ToMap).unwrap();
        assert_eq!(mf[map_pos].label, "独立为新地图");

        let multi = sel(Mode::Cards, 2);
        assert!(!menu(&multi).iter().any(|it| it.act == Act::Open));
        assert!(menu(&multi).iter().any(|it| it.act == Act::MoveTo));
        assert!(menu(&multi).iter().any(|it| it.act == Act::ExportPng));
        assert!(more(&multi).iter().any(|it| it.act == Act::MoveTo));
        assert!(more(&multi).iter().any(|it| it.act == Act::ExportPng));

        let portal = sel(Mode::Portal, 2);
        assert!(!menu(&portal).iter().any(|it| it.act == Act::ExportPng));
        assert!(!more(&portal).iter().any(|it| it.act == Act::ExportPng));
    }

    #[test]
    fn copy_text_of_formats_cards_and_skips_selected_descendants() {
        use kb_domain::{Instance, Node, Snapshot, node::Status};
        let n1 = Node { id: Id(10), kind: "note".into(), status: Status::Draft, title: "标题一".into(), body: "正文一".into(), aliases: vec![] };
        let n2 = Node { id: Id(20), kind: "note".into(), status: Status::Draft, title: "子卡".into(), body: "子正文".into(), aliases: vec![] };
        let n3 = Node { id: Id(30), kind: "note".into(), status: Status::Draft, title: "仅标题".into(), body: String::new(), aliases: vec![] };
        let mut snap = Snapshot::default();
        for n in [n1, n2, n3] {
            snap.nodes.insert(n.id, n);
        }
        snap.instances.push(Instance { id: Id(1), node: Id(10), region: Id(0), parent: None, pos: [0.0, 0.0], size: None, style: None, z: None, pad: None });
        snap.instances.push(Instance { id: Id(2), node: Id(20), region: Id(0), parent: Some(Id(1)), pos: [0.0, 0.0], size: None, style: None, z: None, pad: None });
        snap.instances.push(Instance { id: Id(3), node: Id(30), region: Id(0), parent: None, pos: [0.0, 0.0], size: None, style: None, z: None, pad: None });
        assert_eq!(copy_text_of(&snap, &[Id(1), Id(2), Id(3)]), "标题一\n正文一\n\n仅标题");
        let long = "First sentence here. And this continues into a much longer single paragraph with many words.";
        let pdf = "这是从排版很宽的电子文档复制到白板上的一段很长的文字，原本第一行一直到这里才\r\n被切断，但复制回来必须仍保留原来的断行。";
        for raw in [long, pdf] {
            let n = snap.nodes.get_mut(&Id(10)).unwrap();
            (n.title, n.body) = crate::paste::parse_pasted_text(raw).unwrap();
            assert_eq!(copy_text_of(&snap, &[Id(1)]), raw, "自动取的标题不能再加一遍");
            snap.nodes.get_mut(&Id(10)).unwrap().title = "自己的标题".into();
            assert_eq!(copy_text_of(&snap, &[Id(1)]), format!("自己的标题\n{raw}"));
        }
    }

    #[test]
    fn blank_menu_has_actions_without_a_card_selection() {
        assert_eq!(blank_menu().iter().map(|it| it.act).collect::<Vec<_>>(), [Act::Paste, Act::NewHere, Act::FrameHere, Act::ResetZoom]);
        assert_eq!(blank_menu().first().map(|it| (it.act, it.label)), Some((Act::Paste, "粘贴")));
    }
}
