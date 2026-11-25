//! 白板上的点按和编辑：左键按下 / 松开交给手势、拖线连卡、拖进框、拖线弯把手、建卡、卡片和批注的编辑开始与保存。
//! 写入一律发给命令线程（ops.rs），这里不等结果：拖动松手后卡片按预览位置画着，直到那次写入的快照回来。

use std::{collections::HashSet, time::Instant};

use kb_domain::Id;
use kb_scene::edge_hit::EdgeKey;

use crate::{
    board_page::BoardPage,
    edit::{Edit, Editing},
    interact::Action,
    note_edit::NoteEdit,
    ops::Request,
    page::Cx,
    sketch::Done,
};

impl BoardPage {
    /// 左键按下：交给手势；双击卡片编辑只在卡片级别有效（点和标签太小，没法在上面写字），双击空白处哪一级都能建卡。
    /// 聚焦中只能点这一圈里的卡接着聚焦（不拖、不框选、不建卡：聚焦从不改动保存的位置）。
    pub fn press(&mut self, cx: &mut Cx) {
        let h = Self::here(cx);
        let (snap, theme) = (cx.snap, cx.theme);
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.cancel();
        let Some(p) = l.cursor else { return };
        let tree = self.bar.tree.on;
        if self.sketch.active() && !self.bar.spot.active() && !tree {
            self.sketch.press(p, self.pressure, &l.stage.view, &l.stage.board, theme);
            return;
        }
        // 关系白板里引用了卡的节点：点它就聚焦那张卡（卡在别的白板上也行，取它的第一个实例）。
        let pf = p.map(|v| v as f32);
        let board = &l.stage.board;
        let from_pill = || board.pill_at(pf).and_then(|n| snap.instances.iter().find(|i| i.node == n)).map(|i| i.id);
        if self.bar.spot.active() {
            if let Some(inst) = board.top(pf).or_else(from_pill) {
                self.gesture.selected = [inst].into();
                self.bar.spot.enter(inst, snap, theme, h);
            }
            return;
        }
        if !tree && board.top(pf).is_none()
            && let Some(inst) = from_pill()
        {
            self.gesture.selected = [inst].into();
            self.bar.spot.enter(inst, snap, theme, h);
            return;
        }
        let action = self.gesture.press(p, l.shift, &l.stage.board, &l.stage.view, Instant::now());
        // 树状图里的位置是临时的：只能点选、双击进框，不拖、不框选、不建卡（和聚焦一样，不改库）。
        if tree {
            self.gesture.hold();
        }
        let card = l.stage.board.lod() == kb_theme::Lod::Card;
        // 双击框（展开的或收起的）= 飞进去，哪一级都行；双击卡片才是编辑。
        let shown = l.stage.shown();
        let frame = |id: Id| shown.and_then(|c| c.spaces.at.get(&id).map(|&k| c.spaces.items[k].frame.is_some())).unwrap_or(false);
        match action {
            Some(Action::Create(pos)) if !tree => self.create_at(cx, pos),
            Some(Action::Edit(inst)) if frame(inst) => self.fly_in(cx, inst),
            Some(Action::Edit(inst)) if card && !tree => self.start_edit(cx, inst),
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
                let ids = l.stage.shown().map_or(ids.clone(), |c| crate::ops::lifted(&c.snap, &ids));
                let here = l.stage.camera.here();
                let into = Self::drop_target(cx, &ids).or(here);
                if cx.out.send(Request::Shift { ids: ids.iter().copied().collect(), delta, here, into }) {
                    self.settle = Some((ids, delta));
                }
            }
            Some(Action::Link(from, at)) => self.link(cx, from, at),
            Some(Action::Bend(key, at)) => _ = cx.out.send(Request::Bend { from: key.from, to: key.to, ty: key.ty, at }),
            _ => {}
        }
    }

    /// 从 from 卡的连接点拖线、在 at 松手：松在同一个空间里的另一张卡上才连（跨空间的卡、框都不让连，松手没有任何动静）。
    fn link(&mut self, cx: &mut Cx, from: Id, at: [f64; 2]) {
        let Some(l) = cx.live.as_deref() else { return };
        let Some(to) = l.stage.board.top(at.map(|v| v as f32)).filter(|t| *t != from) else { return };
        let Some(sp) = l.stage.shown().map(|c| &c.spaces) else { return };
        let (Some(&a), Some(&b)) = (sp.at.get(&from), sp.at.get(&to)) else { return };
        if sp.items[a].space == sp.items[b].space && sp.items[b].frame.is_none() {
            let (from, to) = (sp.items[a].node, sp.items[b].node);
            cx.out.send(Request::Connect { from, to, ty: None, note: None });
        }
    }

    /// 拖动松手时鼠标下面最深的那个框（拖着的卡和它们里面的不算）；没有就是 None（留在当前空间）。
    /// 按白板上一帧画出来的矩形找，和看到的一致。
    fn drop_target(cx: &Cx, ids: &HashSet<Id>) -> Option<Id> {
        let l = cx.live.as_deref()?;
        let (c, p) = (l.stage.shown()?, l.cursor?.map(|v| v as f32));
        let (snap, sp) = (&c.snap, &c.spaces);
        let id = |k: usize| snap.instances[sp.items[k].inst].id;
        let depth = |mut k: usize| {
            let mut n = 0;
            for _ in 0..kb_layout::space::DEPTH {
                if ids.contains(&id(k)) {
                    return None;
                }
                match sp.spaces[sp.items[k].space].owner {
                    Some(o) => (k, n) = (o, n + 1),
                    None => break,
                }
            }
            Some(n)
        };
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
    pub fn create_at(&mut self, cx: &mut Cx, pos: [f64; 2]) {
        let card = cx.theme.lod.label_to_card;
        if let Some(l) = cx.live.as_deref_mut() {
            l.stage.camera.cancel();
            if l.stage.board.lod() != kb_theme::Lod::Card {
                l.stage.view.zoom = card * 1.5;
                l.stage.view.center_on(pos);
            }
        }
        let here = cx.live.as_deref().and_then(|l| l.stage.camera.here());
        _ = cx.out.send(Request::Create { pos, here });
    }

    pub fn start_edit(&mut self, cx: &mut Cx, inst: Id) {
        let snap = cx.snap;
        let Some(i) = snap.instances.iter().find(|i| i.id == inst) else { return };
        let Some(n) = snap.nodes.get(&i.node) else { return };
        let (node, title, body) = (i.node, n.title.clone(), n.body.clone());
        // 正在编辑的别的卡先保存：编辑只有一个槽，直接覆盖会丢掉没存的字。
        self.finish_edit(cx);
        let Some(l) = cx.live.as_deref() else { return };
        self.gesture.selected = [inst].into();
        self.editing = Some(Editing::Card(Edit::new(inst, node, title, body, l.stage.board.space())));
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
    fn save_card(cx: &mut Cx, e: Edit) {
        let title = Some(e.title).filter(|t| !t.trim().is_empty() && *t != e.start.0);
        let body = Some(e.body).filter(|b| *b != e.start.1);
        if title.is_some() || body.is_some() {
            cx.out.send(Request::Patch { node: e.node, title, body });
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
