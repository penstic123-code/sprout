//! 白板上的点按：左键按下 / 松开交给手势、拖线连卡、拖进框、拖线弯把手、手柄改大小、落脚规矩。建东西在 board_create.rs，编辑的开始与保存在 edit_flow.rs。
//! 写入一律发给命令线程（ops.rs），这里不等结果：拖动松手后卡片按预览位置画着，直到那次写入的快照回来。

use std::{collections::HashSet, time::Instant};

use kb_domain::{Id, Snapshot, media::Media};
use kb_scene::{Board, Viewport, components::Hit, edge_hit::EdgeKey, fit, marks::Handles, ui::InkTool};
use kb_theme::{Lod, Theme};

use crate::{
    board_page::BoardPage,
    edit::Editing,
    interact::{Action, Grab, Mods},
    note_edit::NoteEdit,
    ops::{Request, Ticket},
    overlay::Patch,
    overlays::Effect,
    page::Cx,
    sketch::Done,
};

/// 自由文字的功能名（kb-scene marks.rs，手柄和卡多高都认它）。
pub use kb_scene::marks::TEXT;

/// 实例此刻的尺寸（局部单位）和功能名。白板画着它就是空间里量好的那一个（kb-scene fit.rs：画、点中、选中框同一个）；
/// 没画着（别的页问）按实例写的，没写按皮肤卡片级的默认大小。
pub(crate) fn size_of(theme: &Theme, snap: &Snapshot, inst: Id, drawn: Option<&kb_scene::space::SpaceView>) -> Option<([f64; 2], String)> {
    let i = snap.instance(inst)?;
    let kind = snap.nodes.get(&i.node)?.kind.clone();
    let skin = || theme.look(Lod::Card, &kind, &[], None, None, &[]).style.size.map(f64::from);
    let size = match drawn.and_then(|sp| sp.at.get(&inst).map(|&k| sp.items[k].size)) {
        Some(z) => z,
        None => i.size.map_or_else(skin, |[w, h]| if h > kb_domain::instance::AUTO_H { [w, h] } else { [w, skin()[1]] }),
    };
    Some((size, kind))
}

/// 白板卡片上点击第 idx 条待办方框：翻转 `[ ]` <-> `[x]` 的改写规矩在 kb-domain（`markdown_write::toggle_task`），这里只包成一次独立撤销的 Rewrite 请求。
fn toggle_card_task(snap: &Snapshot, inst: Id, idx: usize) -> Option<Request> {
    let node = snap.instance(inst)?.node;
    let (range, old, new) = kb_domain::markdown_write::toggle_task(&snap.nodes.get(&node)?.body, idx)?;
    Some(Request::Rewrite { node, range, old, new, join: false })
}

/// 从一组白板实例里取出非框卡片的去重有序节点 id。
pub(crate) fn card_nodes(snap: &Snapshot, insts: &HashSet<Id>) -> Vec<Id> {
    let mut nodes: Vec<Id> = insts
        .iter()
        .filter_map(|&inst| snap.instance(inst).filter(|i| !kb_domain::board::is_frame(snap, i)).map(|i| i.node))
        .collect();
    nodes.sort();
    nodes.dedup();
    nodes
}

/// 卡锁住了没有（kb_domain::prop::LOCKED）：锁住的不跟着拖、不出手柄。
pub(crate) fn locked(snap: &Snapshot, inst: Id) -> bool {
    snap.instance(inst).is_some_and(|i| kb_domain::prop::flag(snap, i.node, kb_domain::prop::LOCKED))
}

/// 此刻能改大小的那张卡或子白板：只选中一张、没锁、画在屏上。
/// 框（子白板）可拉大留白，缩小不小于包住子项的最小尺寸（`SpaceView::min_size`）。
/// k = 局部单位 / 当前空间的世界单位（屏上宽 ÷ 缩放 是世界宽）；最小尺寸取 [edit]，照片的高跟着比例。
pub fn grab(theme: &Theme, snap: &Snapshot, board: &Board, view: &Viewport, selected: &HashSet<Id>) -> Option<Grab> {
    let mut it = selected.iter().copied();
    let (Some(id), None) = (it.next(), it.next()) else { return None };
    if locked(snap, id) {
        return None;
    }
    let rect = board.index().rect(id)?;
    let w = f64::from(rect[2] - rect[0]) / view.scale();
    if w <= 0.0 {
        return None;
    }
    let e = &theme.edit;
    if board.is_frame(id) {
        let sp = &board.drawn()?.spaces;
        let s = sp.items[*sp.at.get(&id)?].size;
        if s[0] <= 0.0 {
            return None;
        }
        let content = sp.min_size(id).unwrap_or(e.min_card);
        let min = [content[0].max(e.min_card[0]), content[1].max(e.min_card[1])];
        return Some(Grab { id, rect, set: Handles::All, k: s[0] / w, min });
    }
    let (s, kind) = size_of(theme, snap, id, board.drawn().map(|c| &c.spaces))?;
    if s[0] <= 0.0 {
        return None;
    }
    let set = Handles::of(&kind);
    let min = match set {
        Handles::Corners => [e.min_photo, e.min_photo * s[1] / s[0]],
        Handles::Width => [e.min_card[0], 0.0],
        Handles::All => e.min_card,
    };
    Some(Grab { id, rect, set, k: s[0] / w, min })
}

impl BoardPage {
    /// 左键按下（已归白板：按在正开着的就地编辑里的不到这里，edit_press.rs）：点卡页脚的"⋯"开右键菜单；否则交给手势。
    /// 双击卡片打开它（`open_card`）；双击空白：卡片级在那里新建一张卡并进编辑（和 N、工具条的卡片工具同一条 `create_at`），远看时区域空地飞过去。
    /// 聚焦中只能点这一圈里的卡接着聚焦（不拖、不框选、不建卡：聚焦从不改动保存的位置）。
    pub fn press(&mut self, cx: &mut Cx) {
        let h = Self::here(cx);
        let (snap, theme) = (cx.snap, cx.theme);
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.cancel();
        let Some(p) = l.cursor else { return };
        self.tap = None;
        // 右键菜单、边缘去处签菜单、工具条的弹块开着时点别处：收起，这一下照常往下走（托盘是常驻抽屉，拖卡进去要在白板上按，不收）；
        // 只有还没选的贴纸选单例外：这一下只收起，不贴。
        self.menu.close();
        self.edge_tags.close();
        let picking = self.toolbar.picking_deco();
        self.toolbar.dismiss();
        if picking && self.sketch.tool == InkTool::Deco {
            return;
        }
        if self.sketch.active() && !self.spot.active() {
            self.sketch.press(p, self.pressure, &l.stage.view, &l.stage.board, theme);
            return;
        }
        // 关系白板里引用了卡的节点：点它就聚焦那张卡（卡在别的白板上也行，取它的第一个实例）。
        let pf = p.map(|v| v as f32);
        let board = &l.stage.board;
        let from_pill = || board.hits().pill_at(pf).and_then(|n| kb_domain::board::placed(snap, n).next()).map(|i| i.id);
        if self.spot.active() {
            if let Some(inst) = board.index().top(pf).or_else(from_pill) {
                self.gesture.sel.set([inst]);
                self.spot.enter(inst, snap, theme, h);
            } else {
                self.spot.exit();
            }
            return;
        }
        let placing = self.sketch.tool.places();
        if !placing {
            // 组件里引用的卡（视图的行、关系白板的节点）：松手时没拖就聚焦它，拖了就按落点写属性（release）。
            if board.index().top(pf).is_none()
                && let Some((rect, node)) = board.hits().pill_rect_at(pf)
            {
                self.gesture.press_row(node, rect, p);
                return;
            }
            // 组件里别的点按处（方框、是非格、✓ / ✗、翻页钮）：和页面同一份（`Effect::of_hit`）。
            // 表格的格子和＋：表格没选中时和卡一样走手势（单击选中、拖动移走，否则格子铺满表身，表永远选不上）；
            // 已选中时先当拖动起手、松手没拖才算点它（`release`，同卡：拖 = 移，点 = 用），Shift 点是加减选中。
            let hit = if board.index().top(pf).is_none() { board.hits().hit_at(pf) } else { None };
            match &hit {
                Some(Hit::Cell(c, ..) | Hit::Add(c, _)) if self.gesture.sel.contains(c) && !l.shift => self.tap = hit.clone(),
                Some(Hit::Cell(..) | Hit::Add(..)) => {}
                Some(h) => {
                    if let Some(e) = Effect::of_hit(h, snap) {
                        self.apply(cx, e);
                        return;
                    }
                }
                None => {}
            }
            // 音视频卡片上的播放/暂停钮：点它直接播放或暂停。
            if let Some(inst) = board.hits().play_at(pf)
                && let Some(root) = l.surface.root.as_deref()
                && let Some(node) = snap.instance(inst).and_then(|i| snap.nodes.get(&i.node))
                && let Some((src, m)) = kb_domain::media::first(&node.body).filter(|(_, m)| *m != Media::Image)
                && self.player.play_file(root, &src, m)
            {
                return;
            }
            // 白板录音卡波形条：点击立即跳转到对应进度，按住横向拖动可实时快进/倒退。
            if let Some((inst, rect)) = board.hits().wave_at(pf)
                && let Some(root) = l.surface.root.as_deref()
                && let Some(node) = snap.instance(inst).and_then(|i| snap.nodes.get(&i.node))
                && let Some((src, Media::Audio)) = kb_domain::media::first(&node.body)
                && let Some(shape) = self.probe.shapes().get(src.as_str())
            {
                let frac = ((pf[0] - rect[0]) / (rect[2] - rect[0]).max(1.0)).clamp(0.0, 1.0);
                if self.player.seek_file(root, &src, frac, shape.secs) {
                    self.scrub = Some((src.into(), rect, shape.secs));
                    return;
                }
            }
            // 卡片上的待办方框：直接切换完成态（走 Rewrite，可撤销）。
            if let Some((inst, idx)) = board.hits().check_at(pf)
                && let Some(req) = toggle_card_task(snap, inst, idx)
            {
                cx.out.send(req);
                return;
            }
            // 页脚的"⋯"：点它开右键菜单（真控件，PX4 画的点）。
            if let Some(inst) = board.hits().more_at(pf) {
                let [x, y] = board.index().rect(inst).map_or(pf, |r| [pf[0], r[3]]);
                self.open_menu(cx, inst, [x, y]);
                return;
            }
        }
        let grab = grab(theme, snap, &l.stage.board, &l.stage.view, self.gesture.sel.cards());
        let mods = Mods { shift: l.shift, alt: l.alt };
        let alt = l.alt;
        // 没有知识库可写（`--fake` 的假数据）就和锁住的卡一样拖不动：不然预览跟手、松手写不进去，卡被"弹回原位"。
        let readonly = cx.out.ops.is_none();
        let action = self.gesture.press(p, mods, &l.stage.board, &l.stage.view, Instant::now(), grab, &|i| readonly || locked(snap, i), &theme.edit, placing);
        // 双击卡片 = 聚焦放大看（全 LOD 级别皆可）；双击区域名、收起的框 = 飞过去装下它；双击空白：卡片级新建卡，远看时区域空地飞过去。
        let frame = |id: Id| l.stage.board.is_frame(id);
        match action {
            Some(Action::Edit(id)) if cx.snap.components.get(&id).is_some_and(|c| c.kind == kb_domain::portal::KIND) => {
                if let Some(p) = cx.snap.components.get(&id).and_then(|c| serde_json::from_str::<kb_domain::portal::Portal>(&c.data).ok()) {
                    self.teleport(cx, p.to);
                }
            }
            // 双击区域名 = 就地改名（点名字只飞过去，改名要双击）；框的别处双击还是飞过去。
            Some(Action::Edit(inst)) if frame(inst) && l.stage.board.index().name_at(p.map(|v| v as f32)) == Some(inst) => self.start_rename(cx, inst),
            Some(Action::Edit(inst)) if frame(inst) => self.fit(cx, inst),
            Some(Action::Fit(inst)) => self.fit(cx, inst),
            Some(Action::New(pos)) => {
                let style = self.toolbar.card_style(cx.theme);
                self.create_at(cx, pos, None, style);
            }
            Some(Action::JumpLink(node)) => self.jump(cx, node),
            // Alt + 双击卡片：在右侧并排打开可编辑浮窗。
            Some(Action::Edit(inst)) if alt => {
                if let Some(i) = cx.snap.instance(inst) {
                    self.float_windows.peek(cx.snap, crate::float_window::Peek::Card(i.node));
                }
            }
            // 双击录音、视频卡是放 / 打开（design/canvas-objects.md「交互」播放），自由文字是原地编辑，别的卡在统一可编辑浮窗中打开，各 LOD 级别通用。
            Some(Action::Edit(inst)) => self.open_card(cx, inst),
            Some(Action::Bend(key, None)) => _ = cx.out.send(Request::Bend { from: key.from, to: key.to, ty: key.ty, at: None }),
            Some(Action::Note(line)) => {
                let rel = l.stage.board.hits().edges.relation(&line);
                self.editing = Some(Editing::Note(NoteEdit::new(EdgeKey::of(rel), rel.note.clone())));
            }
            _ => {}
        }
    }

    /// 回车：只选中一张卡片时打开它；区域没有"进入"，回车不动它。
    pub fn open_selected(&mut self, cx: &mut Cx) {
        let Some(inst) = self.gesture.sel.single() else { return };
        if !cx.live.as_ref().is_some_and(|l| l.stage.board.is_frame(inst)) {
            self.open_card(cx, inst);
        }
    }

    /// 打开一张卡（双击、回车、右键"打开"）：录音、视频卡是放 / 打开，自由文字原地编辑，别的卡打开统一可编辑浮窗。
    pub fn open_card(&mut self, cx: &mut Cx, inst: Id) {
        if self.play(cx, inst) {
            return;
        }
        match size_of(cx.theme, cx.snap, inst, None) {
            Some((_, kind)) if kind == TEXT => self.start_edit(cx, inst),
            _ => {
                // 读着书时打开这本书的摘录卡 = 回跳到原文（read_page/）；别的直接打开统一可编辑卡片浮窗。
                if let Some(i) = cx.snap.instance(inst)
                    && !self.overlays.read.goto(cx.snap, i.node)
                {
                    self.float_windows.open_card(i.node, Some(inst));
                }
            }
        }
    }

    pub fn release(&mut self, cx: &mut Cx) {
        if self.scrub.take().is_some() {
            return;
        }
        let tapped = self.tap.take();
        let Some(l) = cx.live.as_deref_mut() else { return };
        self.pressure = 1.0;
        if let Some(done) = self.sketch.release(cx.snap, l.stage.camera.here(), &l.stage.board, &l.stage.view, cx.theme) {
            match done {
                // 套索、贴纸用完回选取（sketch.rs after）。
                Done::Select(ids, strokes) => self.gesture.sel.set_lasso(ids, strokes),
                Done::Draw(args) => _ = cx.out.send(Request::Draw(args)),
                Done::Erase(ids) => _ = cx.out.send(Request::Erase(ids)),
            }
            return;
        }
        match self.gesture.release(Mods { shift: l.shift, alt: l.alt }, &l.stage.view) {
            // 拿着卡片 / 文字 / 白板工具点了一下：无论在空白还是子白板内都直接创建，建完自动切回选取工具。
            Some(Action::Tap(pos)) if self.sketch.tool.places() => {
                match self.sketch.placed() {
                    InkTool::Text => self.create_at(cx, pos, Some(TEXT), None),
                    InkTool::Board => self.create_board_at(cx, pos),
                    InkTool::Sheet => self.create_sheet_at(cx, pos),
                    InkTool::Portal => self.create_portal_at(cx, pos),
                    _ => {
                        let style = self.toolbar.card_style(cx.theme);
                        self.create_at(cx, pos, None, style);
                    }
                }
            }
            Some(Action::Move(ids, delta)) => {
                // 框和它里面的卡一起选中时只拖框（里面的跟着走），预览和写入用同一份。
                let ids = l.stage.board.drawn().map_or(ids.clone(), |c| kb_layout::space::lifted(&c.snap, &ids));
                use crate::cross_drop::{Source, Target};
                let Some(p) = l.cursor.map(|p| p.map(|v| v as f32)) else { return };
                let frame = ids.iter().any(|id| cx.snap.instance(*id).is_some_and(|i| kb_domain::board::is_frame(cx.snap, i)));
                let source = if frame { Source::Frame } else { Source::Board };
                if let Some(goal) = crate::cross_drop::target(cx.nav, source, p) {
                    let mut instances: Vec<_> = ids.iter().copied().collect();
                    instances.sort();
                    match goal {
                        Target::Inbox => {
                            let ticket = cx.out.send(Request::Unplace(instances));
                            if ticket.is_some() { self.gesture.sel.clear(); }
                            self.overlay.push(ticket, Patch::Move(ids, delta));
                        }
                        Target::Chat if frame => self.drop_cards(cx, instances, goal),
                        _ => self.drop_cards(cx, card_nodes(cx.snap, &ids), goal),
                    }
                    return;
                }
                // 松在视图里的一张目标卡上：挂到它下面；松在收卡的视图上：写上视图要的属性。两种都是卡回原处（不挪位置）。
                let nodes = || ids.iter().filter_map(|i| cx.snap.instance(*i)).map(|i| i.node).collect();
                if let Some(to) = l.cursor.and_then(|p| l.stage.board.hits().parent_at(p.map(|v| v as f32))) {
                    cx.out.send(Request::Reparent { nodes: nodes(), to });
                    return;
                }
                if let Some(props) = l.cursor.and_then(|p| l.stage.board.hits().drop_at(p.map(|v| v as f32))) {
                    cx.out.send(Request::SetProps { nodes: nodes(), props });
                    return;
                }
                let here = l.stage.camera.here();
                let into = Self::drop_target(cx, &ids).or(here);
                let ticket = cx.out.send(Request::Shift { ids: ids.iter().copied().collect(), delta, here, into });
                if ticket.is_some() {
                    // 拖的和落进的框外面各层的区域，松手后压着兄弟就出"让开"钮。
                    self.room.arm(cx.snap, ids.iter().copied().chain(into));
                }
                self.overlay.push(ticket, Patch::Move(ids, delta));
            }
            Some(Action::Link(from, at)) => self.link(cx, from, at),
            Some(Action::Swipe(view, by)) => {
                if let Some(nav) = kb_scene::components::view::turn(by, cx.theme.week.turn * cx.live.as_ref().map_or(1.0, |l| l.stage.view.dpr as f32)) {
                    self.views.step(view, nav);
                }
            }
            Some(Action::Fit(inst)) => self.fit(cx, inst),
            Some(Action::AutoSize(inst)) => {
                if let Some(i) = cx.snap.instance(inst) {
                    let auto = kb_domain::instance::AUTO_H;
                    cx.out.send(Request::Resize { inst, pos: i.pos, size: [auto, auto] });
                }
            }
            Some(Action::JumpLink(node)) => self.jump(cx, node),
            Some(Action::Resize { id, shift, drag, size }) => {
                let ticket = Self::resize(cx, id, shift, size);
                self.overlay.push(ticket, Patch::Move(HashSet::from([id]), drag));
                self.overlay.push(ticket, Patch::Size(id, size));
                self.room.arm(cx.snap, [id]);
            }
            Some(Action::Bend(key, at)) => {
                let ticket = cx.out.send(Request::Bend { from: key.from, to: key.to, ty: key.ty.clone(), at: at.map(|(a, _)| a) });
                if let Some((_, through)) = at {
                    self.overlay.push(ticket, Patch::Bend(key, through));
                }
            }
            // 视图的行拖到另一张目标卡上：挂到它下面；拖到收卡的地方（别的列、四象限的别处）：写上那里要的属性；落在别处什么也不做。
            Some(Action::Row(node, Some(at))) => {
                let at = at.map(|v| v as f32);
                if let Some(to) = l.stage.board.hits().parent_at(at).filter(|&to| to != node) {
                    cx.out.send(Request::Reparent { nodes: vec![node], to });
                } else if let Some(props) = l.stage.board.hits().drop_at(at) {
                    cx.out.send(Request::SetProps { nodes: vec![node], props });
                }
            }
            Some(Action::Row(node, None)) => {
                if let Some(inst) = kb_domain::board::placed(cx.snap, node).next().map(|i| i.id) {
                    let h = Self::here(cx);
                    self.gesture.sel.set([inst]);
                    self.spot.enter(inst, cx.snap, cx.theme, h);
                }
            }
            // 表格已选中、按在格子 / ＋上没拖就松手：打字、加行列。
            None => {
                if let Some(e) = tapped.and_then(|h| Effect::of_hit(&h, cx.snap)) {
                    self.apply(cx, e);
                }
            }
            _ => {}
        }
    }

    /// 从 from 卡的连接点拖线、在 at 松手：允许跨白板连卡、也允许连到另一个子白板（区域名或框身）；
    /// 落在空白处则原地新建一张相连的卡片并直接开始输入。
    fn link(&mut self, cx: &mut Cx, from: Id, at: [f64; 2]) {
        let Some(l) = cx.live.as_deref() else { return };
        let pf = at.map(|v| v as f32);
        let here = l.stage.camera.here();
        let parent_of_from = cx.snap.instance(from).and_then(|i| i.parent);
        let to = l
            .stage
            .board
            .index()
            .top(pf)
            .or_else(|| l.stage.board.index().name_at(pf))
            .or_else(|| {
                l.stage
                    .board
                    .index()
                    .region_at(pf)
                    .filter(|&r| Some(r) != here && Some(r) != parent_of_from)
            })
            .filter(|t| *t != from);
        let Some(to) = to else {
            let Some(from_node) = l
                .stage
                .board
                .drawn()
                .and_then(|c| c.spaces.at.get(&from).map(|&a| c.spaces.items[a].node))
                .or_else(|| cx.snap.instance(from).map(|i| i.node))
            else {
                return;
            };
            let world_pos = l.stage.view.to_world(at);
            let style = self.toolbar.card_style(cx.theme);
            self.create_connected_at(cx, world_pos, from_node, style);
            return;
        };
        let Some(sp) = l.stage.board.drawn().map(|c| &c.spaces) else { return };
        let (Some(&a), Some(&b)) = (sp.at.get(&from), sp.at.get(&to)) else { return };
        let (from_node, to_node) = (sp.items[a].node, sp.items[b].node);
        if from_node != to_node {
            cx.out.send(Request::Connect { from: from_node, to: to_node, ty: None, note: None, remove: false });
        }
    }

    /// 改大小松手：中心挪 shift、新尺寸 size（实例所在空间的局部单位，框里的卡也一样，interact.rs 已换好）。
    /// 子白板拉的是整个框，实例存的是框身（顶上的名字版面现算）。
    /// 普通卡保留四角预览的宽高。照片、视频和自由文字跟内容量高，写 AUTO_H，上边留在原处。
    fn resize(cx: &mut Cx, id: Id, shift: [f64; 2], size: [f64; 2]) -> Option<Ticket> {
        let (snap, theme) = (cx.snap, cx.theme);
        let i = snap.instance(id)?;
        let mut pos = [i.pos[0] + shift[0], i.pos[1] + shift[1]];
        let mut size = size;
        let live = cx.live.as_deref();
        if live.is_some_and(|l| l.stage.board.is_frame(id)) {
            size = cx.space.geometry.body(size);
        } else if let Some(node) = snap.nodes.get(&i.node) && Handles::of(&node.kind) != Handles::All {
            let drawn = live.and_then(|l| l.stage.board.drawn());
            let (s, _) = size_of(theme, snap, id, drawn.map(|c| &c.spaces))?;
            let h = drawn.and_then(|c| c.basis.contents.get(&i.node).map(|ct| fit::of(theme, &c.basis, i, node, ct, Some(size[0]))[1])).unwrap_or(s[1]);
            pos[1] = i.pos[1] - s[1] / 2.0 + h / 2.0;
            size[1] = kb_domain::instance::AUTO_H;
        }
        cx.out.send(Request::Resize { inst: id, pos, size })
    }

    /// 鼠标下面最深的那个框（拖着的卡和它们里面的不算）；没有就是 None（留在当前空间）。
    /// 按白板上一帧画出来的矩形找，和看到的一致。
    pub fn drop_target(cx: &Cx, ids: &HashSet<Id>) -> Option<Id> {
        Self::frame_at(cx, cx.live.as_deref()?.cursor?.map(|v| v as f32), ids)
    }

    /// 屏幕点 p 下面最深的那个框（ids 和它们里面的不算）；拖动松手、拖进文件、新建卡、托盘落卡共用这一个判断。
    pub(crate) fn frame_at_board(board: &kb_scene::Board, p: [f32; 2], ids: &HashSet<Id>) -> Option<Id> {
        let c = board.drawn()?;
        let (snap, sp) = (&c.snap, &c.spaces);
        let id = |k: usize| snap.instances[sp.items[k].inst].id;
        // 嵌了几层；自己或外面哪层是拖着的就不算。
        let depth = |k: usize| sp.ancestors(k).try_fold(0usize, |n, x| (!ids.contains(&id(x))).then_some(n + 1));
        board
            .index()
            .within([p[0], p[1], p[0], p[1]])
            .into_iter()
            .filter_map(|f| sp.at.get(&f).copied().filter(|&k| sp.items[k].frame.is_some()))
            .filter_map(|k| Some((depth(k)?, id(k))))
            .max_by_key(|&(n, _)| n)
            .map(|(_, f)| f)
    }

    /// 屏幕点 p 的落脚空间：下面最深的框（ids 和它们里面的不算），没有就是当前空间 here。
    /// 新建（卡、白板、表格、传送门）、托盘落卡、笔迹归属共用这一个，"落在哪"只有一种答案。
    pub(crate) fn landing(board: &kb_scene::Board, p: [f32; 2], ids: &HashSet<Id>, here: Option<Id>) -> Option<Id> {
        Self::frame_at_board(board, p, ids).or(here)
    }

    fn frame_at(cx: &Cx, p: [f32; 2], ids: &HashSet<Id>) -> Option<Id> {
        Self::frame_at_board(&cx.live.as_deref()?.stage.board, p, ids)
    }

    /// Delete / Backspace：删选中的卡和区域，或删选中的连线。
    pub fn delete_selected(&mut self, cx: &mut Cx) {
        let mut ids: Vec<Id> = self.gesture.sel.cards().iter().copied().collect();
        ids.sort();
        if !ids.is_empty() {
            self.act(cx, crate::board_act::Act::Delete, &ids, None);
        } else if let Some(key) = self.gesture.sel.take_edge() {
            cx.out.send(Request::Connect { from: key.from, to: key.to, ty: Some(key.ty), note: None, remove: true });
        }
    }

    /// 右键：指着卡、区域名出菜单；指着连线选中连线（出命名 / 删除浮条）；指着展开的框身空处出菜单；指着空白收起菜单。
    pub fn context_menu(&mut self, cx: &mut Cx) {
        let Some(l) = cx.live.as_deref() else { return };
        let Some(p) = l.cursor else { return };
        let at = p.map(|v| v as f32);
        let board = &l.stage.board;
        if let Some(hit) = board.index().name_at(at).or_else(|| board.index().top(at)) {
            self.open_menu(cx, hit, at);
            return;
        }
        if let Some(line) = board.hits().edges.near(at).filter(|l| board.hits().edges.relation(l).status != kb_domain::RelationStatus::Suggested) {
            self.menu.close();
            self.gesture.sel.set_edge(EdgeKey::of(board.hits().edges.relation(line)));
            return;
        }
        let Some(hit) = board.index().region_at(at) else {
            self.menu.open(at, crate::board_act::blank_menu(), Vec::new(), None);
            return;
        };
        self.open_menu(cx, hit, at);
    }

    /// 在 at 处给 hit 开菜单（右键、页脚"⋯"同一条路）：hit 没选中就先单选它。
    fn open_menu(&mut self, cx: &mut Cx, hit: Id, at: [f32; 2]) {
        let Some(l) = cx.live.as_deref() else { return };
        let board = &l.stage.board;
        if !self.gesture.sel.cards().contains(&hit) {
            self.gesture.sel.set([hit]);
        }
        let mut sel = crate::float_bar::select::Sel::default();
        sel.refresh(cx.snap, cx.theme, board, self.gesture.sel.cards());
        let mut targets: Vec<Id> = sel.targets.iter().copied().collect();
        targets.sort();
        let items = crate::board_act::menu(&sel);
        self.menu.open(at, items, targets, sel.single);
    }
}
