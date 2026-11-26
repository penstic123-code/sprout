//! 白板上的点按和编辑：左键按下 / 松开交给手势、拖线连卡、拖进框、拖线弯把手、四角缩放、建卡、卡片和批注的编辑开始与保存。
//! 写入一律发给命令线程（ops.rs），这里不等结果：拖动松手后卡片按预览位置画着，直到那次写入的快照回来。

use std::{collections::HashSet, time::Instant};

use kb_domain::{Id, Snapshot, media::Media};
use kb_scene::{Board, components::Hit, draw::Rect, edge_hit::EdgeKey, fit};
use kb_theme::{Lod, Theme};

use crate::{
    board_page::BoardPage,
    edit::{Edit, Editing},
    interact::{Action, Grip},
    note_edit::NoteEdit,
    ops::Request,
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

/// 这个功能的卡能不能四角缩放、怎么缩：照片、视频锁比例，自由文字只改宽（design/canvas-objects.md「交互」）。
fn grip_of(kind: &str) -> Option<Grip> {
    match kind {
        TEXT => Some(Grip::Width),
        k if k == Media::Image.kind() || k == Media::Video.kind() => Some(Grip::Ratio),
        _ => None,
    }
}

/// 只有一张卡被选中、它的功能许缩放时：它和它此刻的屏幕矩形。
fn grip(snap: &Snapshot, board: &Board, selected: &HashSet<Id>) -> Option<(Id, Rect, Grip)> {
    let [id] = selected.iter().copied().collect::<Vec<_>>()[..] else { return None };
    let g = grip_of(&snap.nodes.get(&snap.instance(id)?.node)?.kind)?;
    Some((id, board.bounds(selected)?, g))
}

impl BoardPage {
    /// 左键按下：交给手势；双击卡片（打开编辑页、自由文字原地编辑）只在卡片级别有效（点和标签太小，没法在上面写字），双击空白处哪一级都能建卡。
    /// 聚焦中只能点这一圈里的卡接着聚焦（不拖、不框选、不建卡：聚焦从不改动保存的位置）。
    pub fn press(&mut self, cx: &mut Cx) {
        let h = Self::here(cx);
        let (snap, theme) = (cx.snap, cx.theme);
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.cancel();
        let Some(p) = l.cursor else { return };
        let tree = self.tree.on;
        if self.sketch.active() && !self.spot.active() && !tree {
            self.sketch.press(p, self.pressure, &l.stage.view, &l.stage.board, theme);
            return;
        }
        // 关系白板里引用了卡的节点：点它就聚焦那张卡（卡在别的白板上也行，取它的第一个实例）。
        let pf = p.map(|v| v as f32);
        let board = &l.stage.board;
        let from_pill = || board.pill_at(pf).and_then(|n| snap.instances.iter().find(|i| i.node == n)).map(|i| i.id);
        if self.spot.active() {
            if let Some(inst) = board.top(pf).or_else(from_pill) {
                self.gesture.selected = [inst].into();
                self.spot.enter(inst, snap, theme, h);
            }
            return;
        }
        // 组件里引用的卡（视图的行、关系白板的节点）：松手时没拖就聚焦它，拖了就按落点写属性（release）。
        if !tree && board.top(pf).is_none()
            && let Some((rect, node)) = board.pill_rect_at(pf)
        {
            self.gesture.press_row(node, rect, p);
            return;
        }
        // 视图里的方框、是非格：点一下就写那张卡的属性（design/views.md）。
        if !tree && board.top(pf).is_none()
            && let Some(Hit::Set(node, props)) = board.hit_at(pf)
        {
            cx.out.send(Request::SetProps { nodes: vec![*node], props: props.clone() });
            return;
        }
        let grip = grip(snap, &l.stage.board, &self.gesture.selected).filter(|_| !tree);
        let action = self.gesture.press(p, l.shift, &l.stage.board, &l.stage.view, Instant::now(), grip);
        // 树状图里的位置是临时的：只能点选、双击进框，不拖、不框选、不建卡（和聚焦一样，不改库）。
        if tree {
            self.gesture.hold();
        }
        let card = l.stage.board.lod() == kb_theme::Lod::Card;
        // 双击框（展开的或收起的）= 飞进去，哪一级都行；双击卡片才是编辑。
        let shown = l.stage.board.drawn();
        let frame = |id: Id| shown.and_then(|c| c.spaces.at.get(&id).map(|&k| c.spaces.items[k].frame.is_some())).unwrap_or(false);
        match action {
            Some(Action::Create(pos)) if !tree => self.create_at(cx, pos, None),
            Some(Action::Edit(inst)) if frame(inst) => self.fly_in(cx, inst),
            // 双击录音、视频卡是放 / 打开（design/canvas-objects.md「交互」播放），自由文字是原地编辑，别的卡打开编辑页（page_view.rs）。
            Some(Action::Edit(inst)) if card && !tree => {
                if !self.play(cx, inst) {
                    match size_of(cx.theme, cx.snap, inst) {
                        Some((_, kind)) if kind == TEXT => self.start_edit(cx, inst),
                        _ => {
                            if let Some(i) = cx.snap.instance(inst) {
                                self.page.open(i.node, crate::page_view::Origin::Card(inst));
                            }
                        }
                    }
                }
            }
            Some(Action::Bend(key, None)) if card && !tree => _ = cx.out.send(Request::Bend { from: key.from, to: key.to, ty: key.ty, at: None }),
            Some(Action::Note(line)) if card && !tree => {
                let rel = l.stage.board.relation(&line);
                self.editing = Some(Editing::Note(NoteEdit::new(EdgeKey::of(rel), rel.note.clone())));
            }
            _ => {}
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
        match self.gesture.release(l.shift, &l.stage.view) {
            Some(Action::Move(ids, delta)) => {
                // 框和它里面的卡一起选中时只拖框（里面的跟着走），预览和写入用同一份。
                let ids = l.stage.board.drawn().map_or(ids.clone(), |c| crate::ops::lifted(&c.snap, &ids));
                // 松在视图里的一张目标卡上：挂到它下面；松在收卡的视图上：写上视图要的属性。两种都是卡回原处（不挪位置）。
                let nodes = || ids.iter().filter_map(|i| cx.snap.instance(*i)).map(|i| i.node).collect();
                if let Some(to) = l.cursor.and_then(|p| l.stage.board.parent_at(p.map(|v| v as f32))) {
                    cx.out.send(Request::Reparent { nodes: nodes(), to });
                    return;
                }
                if let Some(props) = l.cursor.and_then(|p| l.stage.board.drop_at(p.map(|v| v as f32))) {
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
            Some(Action::Resize { id, fixed, ratio }) => Self::resize(cx, id, fixed, ratio),
            Some(Action::Bend(key, at)) => _ = cx.out.send(Request::Bend { from: key.from, to: key.to, ty: key.ty, at }),
            // 视图的行拖到另一张目标卡上：挂到它下面；拖到收卡的地方（别的列、四象限的别处）：写上那里要的属性；落在别处什么也不做。
            Some(Action::Row(node, Some(at))) => {
                let at = at.map(|v| v as f32);
                if let Some(to) = l.stage.board.parent_at(at).filter(|&to| to != node) {
                    cx.out.send(Request::Reparent { nodes: vec![node], to });
                } else if let Some(props) = l.stage.board.drop_at(at) {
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

    /// 从 from 卡的连接点拖线、在 at 松手：松在同一个空间里的另一张卡上才连（跨空间的卡、框都不让连，松手没有任何动静）。
    fn link(&mut self, cx: &mut Cx, from: Id, at: [f64; 2]) {
        let Some(l) = cx.live.as_deref() else { return };
        let Some(to) = l.stage.board.top(at.map(|v| v as f32)).filter(|t| *t != from) else { return };
        let Some(sp) = l.stage.board.drawn().map(|c| &c.spaces) else { return };
        let (Some(&a), Some(&b)) = (sp.at.get(&from), sp.at.get(&to)) else { return };
        if sp.items[a].space == sp.items[b].space && sp.items[b].frame.is_none() {
            let (from, to) = (sp.items[a].node, sp.items[b].node);
            cx.out.send(Request::Connect { from, to, ty: None, note: None });
        }
    }

    /// 四角缩放松手：新宽 = 原宽 × ratio；照片按原比例定高，自由文字按文字重算高（fit.rs，和放进来时同一份量法）。
    /// 没动的那个角留在原处，中心跟着挪。都在实例所在空间的局部坐标里算，框里的卡也一样。
    fn resize(cx: &mut Cx, id: Id, fixed: [f64; 2], ratio: f64) {
        let (snap, theme) = (cx.snap, cx.theme);
        let (Some((s, kind)), Some(i)) = (size_of(theme, snap, id), snap.instance(id)) else { return };
        let w = s[0] * ratio;
        let h = match grip_of(&kind) {
            Some(Grip::Width) => snap.nodes.get(&i.node).map_or(s[1], |n| fit::height(theme, &kind, &n.title, &n.body, w, None)),
            _ => s[1] * ratio,
        };
        let corner = [i.pos[0] + fixed[0] * s[0] / 2.0, i.pos[1] + fixed[1] * s[1] / 2.0];
        let pos = [corner[0] - fixed[0] * w / 2.0, corner[1] - fixed[1] * h / 2.0];
        cx.out.send(Request::Resize { inst: id, pos, size: [w, h] });
    }

    /// 拖动松手时鼠标下面最深的那个框（拖着的卡和它们里面的不算）；没有就是 None（留在当前空间）。
    /// 按白板上一帧画出来的矩形找，和看到的一致。
    pub fn drop_target(cx: &Cx, ids: &HashSet<Id>) -> Option<Id> {
        let l = cx.live.as_deref()?;
        let (c, p) = (l.stage.board.drawn()?, l.cursor?.map(|v| v as f32));
        let (snap, sp) = (&c.snap, &c.spaces);
        let id = |k: usize| snap.instances[sp.items[k].inst].id;
        // 嵌了几层；自己或外面哪层是拖着的就不算。
        let depth = |k: usize| sp.ancestors(k).try_fold(0usize, |n, x| (!ids.contains(&id(x))).then_some(n + 1));
        l.stage
            .board
            .within([p[0], p[1], p[0], p[1]])
            .into_iter()
            .filter_map(|f| sp.at.get(&f).copied().filter(|&k| sp.items[k].frame.is_some()))
            .filter_map(|k| Some((depth(k)?, id(k))))
            .max_by_key(|&(n, _)| n)
            .map(|(_, f)| f)
    }

    /// 建好后（Created 回来时）进入编辑。不在卡片级别时先把镜头拉近到卡片级、对准新卡，好在上面写字。
    /// kind：功能名，None 是普通卡；自由文字（TEXT）先用皮肤的默认大小（一行高），保存时按正文写尺寸。
    pub fn create_at(&mut self, cx: &mut Cx, pos: [f64; 2], kind: Option<&'static str>) {
        let card = cx.theme.lod.label_to_card;
        if let Some(l) = cx.live.as_deref_mut() {
            l.stage.camera.cancel();
            if l.stage.board.lod() != kb_theme::Lod::Card {
                l.stage.view.zoom = card * 1.5;
                l.stage.view.center_on(pos);
            }
        }
        let here = cx.live.as_deref().and_then(|l| l.stage.camera.here());
        _ = cx.out.send(Request::Create { pos, here, kind });
    }

    pub fn start_edit(&mut self, cx: &mut Cx, inst: Id) {
        let snap = cx.snap;
        let Some(i) = snap.instances.iter().find(|i| i.id == inst) else { return };
        let Some(n) = snap.nodes.get(&i.node) else { return };
        let (node, title, body, free) = (i.node, n.title.clone(), n.body.clone(), n.kind == TEXT);
        // 正在编辑的别的卡先保存：编辑只有一个槽，直接覆盖会丢掉没存的字。
        self.finish_edit(cx);
        let Some(l) = cx.live.as_deref() else { return };
        self.gesture.selected = [inst].into();
        self.editing = Some(Editing::Card(Edit::new(inst, node, title, body, l.stage.camera.here(), free)));
    }

    /// 保存并结束编辑（卡或批注）。
    pub fn finish_edit(&mut self, cx: &mut Cx) {
        match self.editing.take() {
            Some(Editing::Card(e)) => Self::save_card(cx, e),
            Some(Editing::Note(e)) => Self::save_note(cx, e),
            None => {}
        }
    }

    /// 保存卡：只发真的变了的字段；标题清空算没改。
    /// 自由文字：正文变了，标题跟着取第一行（截短），高按新正文重算（宽不变），改字和改尺寸一个 batch。
    fn save_card(cx: &mut Cx, e: Edit) {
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
        let title = Some(e.title).filter(|t| !t.trim().is_empty() && *t != e.start.0);
        let body = Some(e.body).filter(|b| *b != e.start.1);
        if title.is_some() || body.is_some() {
            cx.out.send(Request::Patch { node: e.node, title, body, resize: None });
        }
    }

    /// 保存批注：没改就不发；写空 = 清掉说明。线已经不在画出来的线里（被删了）就丢掉，不把它连回来。
    fn save_note(cx: &mut Cx, e: NoteEdit) {
        let Some(l) = cx.live.as_deref() else { return };
        if !l.stage.board.edge_lines().iter().any(|x| e.key.is(l.stage.board.relation(x))) {
            return;
        }
        if let Some(note) = e.changed() {
            cx.out.send(Request::Connect { from: e.key.from, to: e.key.to, ty: Some(e.key.ty), note: Some(note) });
        }
    }
}
