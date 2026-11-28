//! 白板上的点按和编辑：左键按下 / 松开交给手势、拖线连卡、拖进框、拖线弯把手、手柄改大小、建卡、卡片和批注的编辑开始与保存。
//! 写入一律发给命令线程（ops.rs），这里不等结果：拖动松手后卡片按预览位置画着，直到那次写入的快照回来。

use std::{collections::HashSet, time::Instant};

use kb_domain::{Id, Snapshot, media::Media};
use kb_scene::{Board, Viewport, edge_hit::EdgeKey, fit, marks::Handles, ui::InkTool};
use kb_theme::{Lod, Theme};

use crate::{
    board_page::BoardPage,
    edit::{Edit, Editing},
    interact::{Action, Grab, Mods},
    note_edit::NoteEdit,
    ops::Request,
    overlays::Effect,
    page::Cx,
    sketch::Done,
};

/// 自由文字的功能名（design/canvas-objects.md「数据」）：只有正文，标题取第一行。
pub const TEXT: &str = "text";
/// 自由文字的标题（文件名、链接用）取第一行的前这么多个字。
const TEXT_TITLE_CHARS: usize = 20;

/// 实例此刻的尺寸（局部坐标）和功能名：写了 size 用它，没写用皮肤卡片级的默认大小（和画的时候同一个来源）。
fn size_of(theme: &Theme, snap: &Snapshot, inst: Id) -> Option<([f64; 2], String)> {
    let i = snap.instance(inst)?;
    let kind = snap.nodes.get(&i.node)?.kind.clone();
    let size = i.size.unwrap_or_else(|| theme.look(Lod::Card, &kind, &[], None, None, &[]).style.size.map(f64::from));
    Some((size, kind))
}

/// 这个功能的卡给哪些手柄：照片、视频只给四角（锁比例），自由文字只改宽，别的卡八个（ui-redesign.md「白板编辑规矩」手柄）。
fn handles_of(kind: &str) -> Handles {
    match kind {
        TEXT => Handles::Width,
        k if k == Media::Image.kind() || k == Media::Video.kind() => Handles::Corners,
        _ => Handles::All,
    }
}

/// 卡锁住了没有（kb_domain::prop::LOCKED）：锁住的不跟着拖、不出手柄。
fn locked(snap: &Snapshot, inst: Id) -> bool {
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
    let (s, kind) = size_of(theme, snap, id)?;
    if s[0] <= 0.0 {
        return None;
    }
    let set = handles_of(&kind);
    let min = match set {
        Handles::Corners => [e.min_photo, e.min_photo * s[1] / s[0]],
        Handles::Width => [e.min_card[0], 0.0],
        Handles::All => e.min_card,
    };
    Some(Grab { id, rect, set, k: s[0] / w, min })
}

impl BoardPage {
    /// 左键按下：连线中点了第二张卡就连上；点卡页脚的"⋯"开右键菜单；否则交给手势；双击卡片（打开编辑页、自由文字原地编辑）只在卡片级别有效（点和标签太小，没法在上面写字），双击空白处哪一级都能建卡。
    /// 聚焦中只能点这一圈里的卡接着聚焦（不拖、不框选、不建卡：聚焦从不改动保存的位置）。
    pub fn press(&mut self, cx: &mut Cx) {
        let h = Self::here(cx);
        let (snap, theme) = (cx.snap, cx.theme);
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.cancel();
        let Some(p) = l.cursor else { return };
        let tree = self.tree.on;
        // 右键菜单开着时点别处：收起，这一下照常往下走。
        self.menu.close();
        self.toolbar.dismiss();
        if let Some(from) = self.linking.take() {
            self.link(cx, from, p);
            return;
        }
        if self.sketch.active() && !self.spot.active() && !tree {
            self.sketch.press(p, self.pressure, &l.stage.view, &l.stage.board, theme);
            return;
        }
        // 关系白板里引用了卡的节点：点它就聚焦那张卡（卡在别的白板上也行，取它的第一个实例）。
        let pf = p.map(|v| v as f32);
        let board = &l.stage.board;
        let from_pill = || board.hits().pill_at(pf).and_then(|n| snap.instances.iter().find(|i| i.node == n)).map(|i| i.id);
        if self.spot.active() {
            if let Some(inst) = board.index().top(pf).or_else(from_pill) {
                self.gesture.selected = [inst].into();
                self.spot.enter(inst, snap, theme, h);
            }
            return;
        }
        // 组件里引用的卡（视图的行、关系白板的节点）：松手时没拖就聚焦它，拖了就按落点写属性（release）。
        if !tree && board.index().top(pf).is_none()
            && let Some((rect, node)) = board.hits().pill_rect_at(pf)
        {
            self.gesture.press_row(node, rect, p);
            return;
        }
        // 组件里别的点按处（方框、是非格、✓ / ✗、翻页钮、表格的格子和＋）：和页面同一份（`Effect::of_hit`）。
        if !tree && board.index().top(pf).is_none()
            && let Some(e) = board.hits().hit_at(pf).and_then(|h| Effect::of_hit(h, snap))
        {
            self.apply(cx, e);
            return;
        }
        // 页脚的功能名：点它开类型菜单（同样的真控件）。
        if !tree && let Some(inst) = board.hits().kind_at(pf) {
            let [x, y] = board.hits().kind_rect(inst).map_or(pf, |r| [r[0], r[3]]);
            self.open_menu(cx, inst, [x, y], true);
            return;
        }
        // 页脚的"⋯"：点它开右键菜单（真控件，PX4 画的点）。
        if !tree && let Some(inst) = board.hits().more_at(pf) {
            let [x, y] = board.index().rect(inst).map_or(pf, |r| [pf[0], r[3]]);
            self.open_menu(cx, inst, [x, y], false);
            return;
        }
        let grab = grab(theme, snap, &l.stage.board, &l.stage.view, &self.gesture.selected).filter(|_| !tree);
        let mods = Mods { shift: l.shift, alt: l.alt };
        // 没有知识库可写（`--fake` 的假数据）就和锁住的卡一样拖不动：不然预览跟手、松手写不进去，卡被"弹回原位"。
        let readonly = cx.out.ops.is_none();
        let action = self.gesture.press(p, mods, &l.stage.board, &l.stage.view, Instant::now(), grab, &|i| readonly || locked(snap, i), &theme.edit);
        // 树状图里的位置是临时的：只能点选、双击进框，不拖、不框选、不建卡（和聚焦一样，不改库）。
        if tree {
            self.gesture.hold();
        }
        let card = l.stage.board.lod() == kb_theme::Lod::Card;
        // 双击框（展开的或收起的）= 飞进去，哪一级都行；双击卡片才是编辑。
        let shown = l.stage.board.drawn();
        let frame = |id: Id| shown.and_then(|c| c.spaces.at.get(&id).map(|&k| c.spaces.items[k].frame.is_some())).unwrap_or(false);
        match action {
            Some(Action::Edit(inst)) if frame(inst) => self.fly_in(cx, inst),
            // 双击录音、视频卡是放 / 打开（design/canvas-objects.md「交互」播放），自由文字是原地编辑，别的卡打开编辑页（page_view.rs）。
            Some(Action::Edit(inst)) if card && !tree => self.open_card(cx, inst),
            Some(Action::Bend(key, None)) if card && !tree => _ = cx.out.send(Request::Bend { from: key.from, to: key.to, ty: key.ty, at: None }),
            Some(Action::Note(line)) if card && !tree => {
                let rel = l.stage.board.hits().edges.relation(&line);
                self.editing = Some(Editing::Note(NoteEdit::new(EdgeKey::of(rel), rel.note.clone())));
            }
            _ => {}
        }
    }

    /// 回车：只选中一张时打开它，和双击同一件事——文件夹、区域飞进子白板，卡走 `open_card`。
    pub fn open_selected(&mut self, cx: &mut Cx) {
        let (Some(&inst), 1) = (self.gesture.selected.iter().next(), self.gesture.selected.len()) else { return };
        if cx.live.as_ref().is_some_and(|l| l.stage.board.is_frame(inst)) {
            self.fly_in(cx, inst);
        } else {
            self.open_card(cx, inst);
        }
    }

    /// 打开一张卡（双击、回车、右键"打开"）：录音、视频卡是放 / 打开，自由文字原地编辑，别的卡聚焦看（focus_view.rs，"展开"再进编辑页）。
    pub fn open_card(&mut self, cx: &mut Cx, inst: Id) {
        if self.play(cx, inst) {
            return;
        }
        match size_of(cx.theme, cx.snap, inst) {
            Some((_, kind)) if kind == TEXT => self.start_edit(cx, inst),
            _ => {
                // 读着书时打开这本书的摘录卡 = 回跳到原文（read_page/）；别的从板上它画着的地方飞出来聚焦看。
                if let Some(i) = cx.snap.instance(inst)
                    && !self.overlays.read.goto(cx.snap, i.node)
                    && let Some(from) = cx.live.as_ref().and_then(|l| l.stage.board.index().rect(inst))
                {
                    self.focus.open(inst, i.node, from);
                }
            }
        }
    }

    pub fn release(&mut self, cx: &mut Cx) {
        let Some(l) = cx.live.as_deref_mut() else { return };
        self.pressure = 1.0;
        if let Some(done) = self.sketch.release(cx.snap, l.stage.camera.here(), &l.stage.view, cx.theme) {
            match done {
                Done::Select(ids) => self.gesture.selected = ids,
                Done::Draw(args) => _ = cx.out.send(Request::Draw(args)),
                Done::Erase(ids) => _ = cx.out.send(Request::Erase(ids)),
            }
            return;
        }
        match self.gesture.release(Mods { shift: l.shift, alt: l.alt }, &l.stage.view) {
            // 拿着卡片 / 文字工具点了一下：点在空白或框里（不是卡上）就建，建完回到选取。
            Some(Action::Tap(pick, pos)) if self.sketch.tool.places() && !self.tree.on && pick.is_none_or(|i| l.stage.board.is_frame(i)) => {
                let tool = std::mem::take(&mut self.sketch.tool);
                if tool == InkTool::Text {
                    self.create_at(cx, pos, Some(TEXT), None);
                } else {
                    let style = self.toolbar.card_style(cx.theme);
                    self.create_at(cx, pos, None, style);
                }
            }
            Some(Action::Move(ids, delta)) => {
                // 框和它里面的卡一起选中时只拖框（里面的跟着走），预览和写入用同一份。
                let ids = l.stage.board.drawn().map_or(ids.clone(), |c| crate::board_steps::lifted(&c.snap, &ids));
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
                if cx.out.send(Request::Shift { ids: ids.iter().copied().collect(), delta, here, into }) {
                    self.gesture.settle(ids, delta);
                }
            }
            Some(Action::Link(from, at)) => self.link(cx, from, at),
            Some(Action::Resize { id, shift, size, fit }) => Self::resize(cx, id, shift, size, fit),
            Some(Action::Bend(key, at)) => _ = cx.out.send(Request::Bend { from: key.from, to: key.to, ty: key.ty, at }),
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
                if let Some(inst) = cx.snap.instances.iter().find(|i| i.node == node).map(|i| i.id) {
                    let h = Self::here(cx);
                    self.gesture.selected = [inst].into();
                    self.spot.enter(inst, cx.snap, cx.theme, h);
                }
            }
            _ => {}
        }
    }

    /// 从 from 卡的连接点拖线、在 at 松手：允许跨白板连卡、也允许连到另一个子白板（区域名或框身）。
    fn link(&mut self, cx: &mut Cx, from: Id, at: [f64; 2]) {
        let Some(l) = cx.live.as_deref() else { return };
        let pf = at.map(|v| v as f32);
        let to = l
            .stage
            .board
            .index()
            .top(pf)
            .or_else(|| l.stage.board.index().name_at(pf))
            .or_else(|| l.stage.board.index().region_at(pf))
            .filter(|t| *t != from);
        let Some(to) = to else { return };
        let Some(sp) = l.stage.board.drawn().map(|c| &c.spaces) else { return };
        let (Some(&a), Some(&b)) = (sp.at.get(&from), sp.at.get(&to)) else { return };
        let (from_node, to_node) = (sp.items[a].node, sp.items[b].node);
        if from_node != to_node {
            cx.out.send(Request::Connect { from: from_node, to: to_node, ty: None, note: None });
        }
    }

    /// 改大小松手：中心挪 shift、新尺寸 size（实例所在空间的局部单位，框里的卡也一样，interact.rs 已换好）。
    /// 自由文字（fit）只改宽：高按文字重算（fit.rs，和放进来时同一份量法），上边留在原处。
    fn resize(cx: &mut Cx, id: Id, shift: [f64; 2], size: [f64; 2], fit: bool) {
        let (snap, theme) = (cx.snap, cx.theme);
        let (Some((s, kind)), Some(i)) = (size_of(theme, snap, id), snap.instance(id)) else { return };
        let mut pos = [i.pos[0] + shift[0], i.pos[1] + shift[1]];
        let mut size = size;
        if fit {
            let h = snap.nodes.get(&i.node).map_or(s[1], |n| fit::height(theme, &kind, &n.title, &n.body, size[0], None));
            pos[1] += (h - s[1]) / 2.0;
            size[1] = h;
        }
        cx.out.send(Request::Resize { inst: id, pos, size });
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

    fn frame_at(cx: &Cx, p: [f32; 2], ids: &HashSet<Id>) -> Option<Id> {
        Self::frame_at_board(&cx.live.as_deref()?.stage.board, p, ids)
    }

    /// 建好后（Created 回来时）进入编辑。pos 是当前空间的坐标；落在展开的框里就进那个框（和拖进文件同一个判断 `frame_at`）。
    /// 卡片级时镜头不动；远看时镜头平滑飞到卡片级、对准新卡（主人：不许瞬间跳近），好在上面写字。飞近后白板自己进了框，编辑照常（board_page.rs 的"离开"只看卡还在不在当前空间里）。
    /// kind：功能名，None 是普通卡；自由文字（TEXT）先用皮肤的默认大小（一行高），保存时按正文写尺寸。
    pub fn create_at(&mut self, cx: &mut Cx, pos: [f64; 2], kind: Option<&'static str>, style: Option<String>) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.cancel();
        let (here, at) = (l.stage.camera.here(), l.stage.view.to_screen(pos).map(|v| v as f32));
        if l.stage.board.lod() != kb_theme::Lod::Card {
            let now = l.start.elapsed().as_secs_f64();
            l.stage.camera.fly_to(&l.stage.view, pos, cx.theme.lod.label_to_card * 1.5, area, now, cx.theme);
            l.window.request_redraw();
        }
        let into = Self::frame_at(cx, at, &HashSet::new()).or(here);
        _ = cx.out.send(Request::Create { pos, here, into, kind, style });
    }

    /// 工具条的"白板"：选中了卡就把它们收进一个新框（框和它里面的卡一起选中时只收框）；什么都没选就在当前视野中心新建一块空白子白板（ops.rs `Request::Frame`，一次撤销）。
    pub fn frame_selected(&mut self, cx: &mut Cx) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref() else { return };
        let ids = l.stage.board.drawn().map_or_else(|| self.gesture.selected.clone(), |c| crate::board_steps::lifted(&c.snap, &self.gesture.selected));
        let at = l.stage.view.to_world([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]);
        cx.out.send(Request::Frame { ids: ids.into_iter().collect(), here: l.stage.camera.here(), at });
    }

    /// 新建一张卡（N、底部工具条的"卡片"钮）：用工具条当前的卡面（toolbar.rs `card_style`），落在光标处（光标不在白板上——比如在工具条上——就在白板露出来的中间），
    /// 和双击空白同一条建卡的路（`create_at`），建好马上可打字。颜色、卡面之后可以在浮条里换。
    pub fn new_card(&mut self, cx: &mut Cx) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref() else { return };
        let inside = |p: &[f64; 2]| p[0] >= area[0] && p[0] < area[2] && p[1] >= area[1] && p[1] < area[3];
        let on_board = l.cursor.filter(inside).filter(|p| self.ui.top([p[0] as f32, p[1] as f32]) == kb_ui::Layer::BASE);
        let at = on_board.unwrap_or([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]);
        let pos = l.stage.view.to_world(at);
        let style = self.toolbar.card_style(cx.theme);
        self.create_at(cx, pos, None, style);
    }

    /// 删除、换页之后：右键菜单和连线起点指着的东西可能没了，一起收掉。
    pub fn drop_targets(&mut self) {
        self.menu.close();
        self.linking = None;
    }

    /// Delete / Backspace：删选中的（命令 `delete`，连线一起删，删区域卡留下）。
    pub fn delete_selected(&mut self, cx: &mut Cx) {
        let mut ids: Vec<Id> = self.gesture.selected.iter().copied().collect();
        ids.sort();
        if !ids.is_empty() {
            self.act(cx, crate::board_act::Act::Delete, &ids, None);
        }
    }

    /// 右键：指着卡、区域名或展开的框身空处就在指针处出菜单（指着的没选中就先单选它）；指着空白收起菜单。
    pub fn context_menu(&mut self, cx: &mut Cx) {
        let Some(l) = cx.live.as_deref() else { return };
        let Some(p) = l.cursor else { return };
        let at = p.map(|v| v as f32);
        let board = &l.stage.board;
        let Some(hit) = board.index().name_at(at).or_else(|| board.index().top(at)).or_else(|| board.index().region_at(at)) else {
            self.menu.close();
            return;
        };
        self.open_menu(cx, hit, at, false);
    }

    /// 在 at 处给 hit 开菜单（右键、页脚"⋯"和页脚功能名同一条路；kinds：开类型菜单）：hit 没选中就先单选它。
    fn open_menu(&mut self, cx: &mut Cx, hit: Id, at: [f32; 2], kinds: bool) {
        let Some(l) = cx.live.as_deref() else { return };
        let board = &l.stage.board;
        if !self.gesture.selected.contains(&hit) {
            self.gesture.selected = [hit].into();
        }
        let mut sel = crate::float_bar::select::Sel::default();
        sel.refresh(cx.snap, cx.theme, board, &self.gesture.selected);
        let mut targets: Vec<Id> = sel.targets.iter().copied().collect();
        targets.sort();
        if kinds {
            self.open_kinds(cx, targets, sel.single, at);
            return;
        }
        let items = crate::board_act::menu(&sel, board.is_frame(hit));
        self.menu.open(at, items, targets, sel.single);
    }

    /// 连线中：起点卡的中心到光标的一条预览线（和从连接点拖线同一个画法）。
    pub fn linking_preview(&self, l: &crate::window::Live, cursor: Option<[f32; 2]>) -> Option<kb_scene::ui::Link> {
        let from = self.linking?;
        let r = l.stage.board.index().rect(from)?;
        let to = cursor.or_else(|| l.cursor.map(|p| p.map(|v| v as f32)))?;
        Some(kb_scene::ui::Link { start: [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0], to })
    }

    pub fn start_edit(&mut self, cx: &mut Cx, inst: Id) {
        let snap = cx.snap;
        let Some(i) = snap.instances.iter().find(|i| i.id == inst) else { return };
        let Some(n) = snap.nodes.get(&i.node) else { return };
        let (node, title, body, free) = (i.node, n.title.clone(), n.body.clone(), n.kind == TEXT);
        // 正在编辑的别的卡先保存：编辑只有一个槽，直接覆盖会丢掉没存的字。
        self.finish_edit(cx);
        self.gesture.selected = [inst].into();
        self.editing = Some(Editing::Card(Edit::new(inst, node, title, body, free)));
    }

    /// 保存并结束编辑（卡或批注）。
    pub fn finish_edit(&mut self, cx: &mut Cx) {
        match self.editing.take() {
            Some(Editing::Card(e)) => Self::save_card(cx, e),
            Some(Editing::Note(e)) => Self::save_note(cx, e),
            Some(Editing::Sheet(e)) => e.save().into_iter().for_each(|r| _ = cx.out.send(r)),
            None => {}
        }
    }

    /// 保存卡（`patch_card`）。新建的卡后面跟一个 Discard：命令线程写完改动还是空的就删掉，撤销里不留"建了又删"（ops.rs Discard，空不空只在那里判）。
    fn save_card(cx: &mut Cx, e: Edit) {
        let discard = e.created.then_some(e.node);
        Self::patch_card(cx, e);
        if let Some(node) = discard {
            cx.out.send(Request::Discard(node));
        }
    }

    /// 只发真的变了的字段；标题清空也是改（卡回到灰的"无标题"）。
    /// 自由文字：正文变了，标题跟着取第一行（截短），高按新正文重算（宽不变），改字和改尺寸一个 batch。
    fn patch_card(cx: &mut Cx, e: Edit) {
        if e.free {
            if e.body == e.start.1 {
                return;
            }
            let first: String = e.body.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(TEXT_TITLE_CHARS).collect();
            let title = Some(first).filter(|t| !t.is_empty() && *t != e.start.0);
            let shown = title.as_deref().unwrap_or(&e.start.0);
            let resize = size_of(cx.theme, cx.snap, e.inst).map(|(s, kind)| (e.inst, [s[0], fit::height(cx.theme, &kind, shown, &e.body, s[0], None)]));
            cx.out.send(Request::Patch { node: e.node, title, body: Some(e.body), resize });
            return;
        }
        let title = Some(e.title).filter(|t| t.trim() != e.start.0.trim());
        let body = Some(e.body).filter(|b| *b != e.start.1);
        if title.is_some() || body.is_some() {
            cx.out.send(Request::Patch { node: e.node, title, body, resize: None });
        }
    }

    /// 保存批注：没改就不发；写空 = 清掉说明。线已经不在画出来的线里（被删了）就丢掉，不把它连回来。
    fn save_note(cx: &mut Cx, e: NoteEdit) {
        let Some(l) = cx.live.as_deref() else { return };
        if !l.stage.board.hits().edges.lines.iter().any(|x| e.key.is(l.stage.board.hits().edges.relation(x))) {
            return;
        }
        if let Some(note) = e.changed() {
            cx.out.send(Request::Connect { from: e.key.from, to: e.key.to, ty: Some(e.key.ty), note: Some(note) });
        }
    }
}
