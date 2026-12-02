//! 目录视图怎么画：树的行用弹层那同一种（kb-ui tree_row），卡用收集盒那张纸（card_face.rs 托盘的小卡），节头也是树行。
//! 常驻的只有树、节头和卡；勾选框和"在白板上看"指着卡才出，批量操作勾了才出。树和卡流都只摆看得见的。

use kb_scene::draw::{Prim, Rect};
use kb_ui::{Cursor, Flags, Icon, Layer, TreeRow, Ui, geom::contains};

use super::{BoardList, Built, Drag, FlowKey, data::{self, Spot}, id, imports, place, switch};
use crate::{
    board_picker::{self, Choice, Key, Mode},
    card_face::{self as card, What},
    inbox_page::Item,
    overlays::PageIn,
    tree_rows,
};

/// 卡在白板上的 高/宽：这张卡的实例写了尺寸用它，没写用皮肤的默认卡大小；还没上板的卡也用默认。
fn aspect(f: &PageIn, c: &data::Card) -> f32 {
    let [w, h] = c
        .inst
        .and_then(|i| crate::canvas::size_of(f.theme, f.snap, i))
        .map(|(s, _)| s)
        .unwrap_or_else(|| {
            let kind = f.snap.nodes.get(&c.node).map_or("", |n| n.kind.as_str());
            f.theme.look(kb_theme::Lod::Card, kind, &[], None, None, &[]).style.size.map(f64::from)
        });
    if w > 0.0 { (h / w) as f32 } else { 1.0 }
}

/// 一张卡面要的几样，和 `inbox` 命令给收集盒的是同一份取法。
fn face(f: &PageIn, node: kb_domain::Id) -> Option<Item> {
    Some(Item::from_node(f.snap.nodes.get(&node)?, f.settings.inbox.text_chars))
}

impl BoardList {
    fn refresh(&mut self, f: &PageIn) {
        if let Some(at) = self.want.take() {
            let main = &f.settings.space.default_board;
            self.board = Spot::Board(at.map_or(Key::Main, |id| board_picker::key_of(f.snap, main, &Choice::Board { id, name: String::new() })));
        }
        if self.built.as_ref().is_some_and(|b| b.rev == f.snap.rev && b.board == self.board) {
            return;
        }
        // 快照没换、只是换了选中的一格：树沿用，只重分节。
        let (boards, roots, imported) = match self.built.take().filter(|b| b.rev == f.snap.rev) {
            Some(b) => (b.boards, b.roots, b.imported),
            None => {
                self.faces.clear();
                self.tree_stale = true;
                let boards = board_picker::forest(f.snap, None);
                let imported = imports::build(f.snap, &mut self.records);
                let roots = data::tree(&boards, imported.as_ref());
                (boards, roots, imported)
            }
        };
        if let Some(root) = &imported
            && let Some(cards) = self.reveal.take()
        {
            let path = imports::holding(root, &cards);
            for &k in &path {
                self.closed.remove(&Spot::Import(k));
            }
            self.board = Spot::Import(path[path.len() - 1]);
            self.picked.clear();
            (self.fresh, self.tree_stale) = (true, true);
        }
        // 选着的那一格没了（撤销、白板删了）：回主白板。
        let there = match self.board {
            Spot::Board(key) => data::find(&boards, key).is_some(),
            Spot::Import(k) => imported.as_ref().is_some_and(|r| imports::find(r, k).is_some()),
        };
        if !there {
            self.board = Spot::Board(Key::Main);
        }
        let sections = match (self.board, &imported) {
            (Spot::Board(key), _) => data::sections(f.snap, &f.settings.space.default_board, &boards, key, f64::from(f.theme.ui.play.row)),
            (Spot::Import(k), Some(root)) => data::imported(f.snap, root, k),
            (Spot::Import(_), None) => Vec::new(),
        };
        let there: std::collections::HashSet<_> = sections.iter().flat_map(|s| s.cards.iter().map(|c| c.key)).collect();
        self.picked.retain(|i| there.contains(i));
        self.serial += 1;
        self.built = Some(Built { rev: f.snap.rev, board: self.board, boards, roots, imported, sections });
    }

    pub(super) fn draw(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        self.refresh(f);
        let (theme, d) = (f.theme, f.dpr);
        self.looks.sync(f.snap, theme);
        let p = place::places(theme, f.area, d);
        // 指针归这一页（没被聊天、导航、弹层盖着）时，悬停和拖动才认。
        let pointer = f.pointer.filter(|q| ui.top(*q) <= crate::layers::COVER);
        let fresh = std::mem::take(&mut self.fresh);
        self.follow_drag(f, pointer);
        switch(ui, theme, f.area, d, true, &mut self.measure);
        self.draw_tree(ui, f, p.tree, pointer, fresh);
        self.draw_flow(ui, f, p.flow, pointer, fresh);
        if !self.picked.is_empty() {
            self.draw_acts(ui, f, p.acts);
        }
        let dragging = self.drag.as_ref().is_some_and(|g| g.press.moved);
        if let (true, Some(q)) = (dragging, f.input.pointer) {
            // 跟着指针的小签：拖着几张。
            let s = theme.ui_style("board_list_drag", &[]);
            let [w, h] = s.size.map(|v| v * d);
            let at: Rect = [q[0] + s.padding * d, q[1] + s.padding * d, q[0] + s.padding * d + w, q[1] + s.padding * d + h];
            let n = format!("{} 张", self.picked.len());
            ui.cursor_hold(Cursor::Grabbing);
            ui.layer(Layer::POPUP, |ui| {
                ui.surface(id("ghost"), at, "board_list_drag");
                ui.label(at, &n, "board_list_drag");
            });
        }
        if self.picker.is_open() {
            let current = match self.board {
                Spot::Board(Key::Board(id)) => Choice::Board { id, name: String::new() },
                Spot::Board(_) => Choice::Main,
                // 在看导入的资料：弹层里没有哪块算"现在这块"。
                Spot::Import(_) => Choice::Book,
            };
            self.picker.frame(ui, theme, d, f.win, f.input.pointer, f.snap, f.space, Mode::Move, &current, None, &f.settings.space.default_board);
        }
        self.picker.busy()
    }

    /// 在勾上的卡上按下、挪开、松在树里另一块白板上 = 搬过去。落点按上一帧树的行认（`draw_tree` 里记 over）。
    fn follow_drag(&mut self, f: &PageIn, pointer: Option<[f32; 2]>) {
        let Some(g) = &mut self.drag else { return };
        if let Some(q) = pointer {
            g.press.track(q, f.theme, f.dpr);
        }
        if f.input.down && !f.input.released {
            return;
        }
        let g = self.drag.take().expect("上面刚看过");
        if g.press.moved {
            self.dragged = true;
            if let Some(key) = g.over {
                self.gather(f.snap, &f.settings.space.default_board, key);
            }
        }
    }

    fn draw_tree(&mut self, ui: &mut Ui, f: &PageIn, r: Rect, pointer: Option<[f32; 2]>, fresh: bool) {
        let d = f.dpr;
        let paper = f.theme.ui_style("board_list_tree", &[]);
        let inner = kb_ui::geom::inset(r, paper.padding * d);
        let indent = f.theme.ui_style("tree_pop_column", &[]).padding * d;
        let row_h = ui.size("list_item")[1];
        ui.surface(id("tree"), r, "board_list_tree");
        let Some(b) = &self.built else { return };
        if std::mem::take(&mut self.tree_stale) {
            self.tree = tree_rows::visible(&b.roots, &self.closed);
        }
        let scroll = id("tree-scroll");
        if fresh && let Some(at) = self.tree.iter().position(|row| row.key == self.board) {
            let top = at as f32 * row_h;
            ui.scroll_into(scroll, top, top + row_h, inner[3] - inner[1]);
        }
        let (rows, board) = (&self.tree, self.board);
        let drag = self.drag.as_mut().filter(|g| g.press.moved);
        let mut over = None;
        let dragging = drag.is_some();
        ui.scroll(scroll, inner, rows.len() as f32 * row_h, |ui, top| {
            let first = (top / row_h).floor() as usize;
            let last = (((top + inner[3] - inner[1]) / row_h).ceil() as usize).min(rows.len());
            for (k, row) in rows.iter().enumerate().take(last).skip(first) {
                let y = inner[1] + k as f32 * row_h - top;
                let at = [inner[0], y, inner[2], y + row_h];
                // 卡只能拖到白板上；导入的那几格不是白板。
                let onto = match row.key {
                    Spot::Board(key) if dragging && row.key != board && pointer.is_some_and(|q| contains(inner, q) && contains(at, q)) => Some(key),
                    _ => None,
                };
                if onto.is_some() {
                    over = onto;
                }
                let line = TreeRow { indent: row.depth as f32 * indent, fold: row.fold, icon: None, name: &row.name, note: &row.note, selected: row.key == board, cursor: onto.is_some() };
                ui.tree_row(id("tree-row").child(k), at, &line);
            }
        });
        if let Some(g) = drag {
            g.over = over;
        }
    }

    fn draw_flow(&mut self, ui: &mut Ui, f: &PageIn, r: Rect, pointer: Option<[f32; 2]>, fresh: bool) {
        let (theme, d) = (f.theme, f.dpr);
        self.shown.clear();
        let Some(b) = &self.built else { return };
        let scroll = id("flow-scroll");
        if fresh {
            ui.scroll_into(scroll, 0.0, r[3] - r[1], r[3] - r[1]);
        }
        if b.sections.is_empty() {
            let gap = theme.ui_style("board_list", &[]).band * d;
            let h = ui.size("list_item")[1];
            ui.label([r[0] + gap, r[1] + gap, r[2], r[1] + gap + h], "还没有卡片", "input_hint");
            return;
        }
        let key = FlowKey { serial: self.serial, width: (r[2] - r[0]).to_bits(), dpr: d.to_bits(), theme: theme.version };
        if self.flow.as_ref().is_none_or(|(have, _)| *have != key) {
            let (folded, faces, measure) = (&self.folded, &mut self.faces, &mut self.measure);
            let sections = &b.sections;
            // 卡高 = min(列宽 × 白板上的高宽比, 内容要的高)：字不放大，下面的空白裁掉。每次重摆只量一遍，和矩形一起缓存。
            let card_h = |k: usize, i: usize, col: f32| {
                let c = &sections[k].cards[i];
                let board = col * aspect(f, c);
                if !faces.contains_key(&c.node) {
                    let Some(item) = face(f, c.node) else { return board };
                    faces.insert(c.node, item);
                }
                let l = card::layout(theme, measure, &What::Card(&faces[&c.node]), col, d, true);
                board.min(l.rect[3] - l.rect[1])
            };
            self.flow = Some((key, place::flow(theme, r[2] - r[0], d, sections.iter().map(|s| (s.cards.len(), folded.contains(&s.key))), card_h)));
        }
        let Some((_, flow)) = &self.flow else { return };
        let (check, go) = (ui.size("check"), theme.ui_style("board_list_go", &[]));
        let [go_w, go_h] = go.size.map(|v| v * d);
        let looks = &self.looks;
        let (sections, folded, picked, faces, shown, measure, drag) = (&b.sections, &self.folded, &self.picked, &mut self.faces, &mut self.shown, &mut self.measure, &mut self.drag);
        ui.scroll(scroll, r, flow.height, |ui, top| {
            let over = pointer.filter(|q| contains(r, *q));
            let left = r[0] + flow.gap;
            let mut prims: Vec<Prim> = Vec::new();
            for &(y, k) in flow.visible_heads(top, r[3] - r[1]) {
                let y = r[1] + y - top;
                let s = &sections[k];
                let name = format!("{}  {}", s.title, s.cards.len());
                let line = TreeRow { indent: 0.0, fold: Some(!folded.contains(&s.key)), icon: None, name: &name, note: "", selected: false, cursor: false };
                ui.tree_row(id("head").child(k), [left, y, r[2] - flow.gap, y + flow.head], &line);
            }
            for slot in flow.visible_slots(top, r[3] - r[1]) {
                let c = &sections[slot.section].cards[slot.index];
                let node = c.node;
                let (x, y) = (left + slot.x, r[1] + slot.y - top);
                let cell = [x, y, x + flow.col, y + slot.h];
                if !faces.contains_key(&node) {
                    let Some(item) = face(f, node) else { continue };
                    faces.insert(node, item);
                }
                let what = What::Card(&faces[&node]);
                let mut l = card::layout(theme, measure, &what, flow.col, d, true);
                // 纸跟着格子高：格子多高纸就多高。
                l.rect[3] = l.rect[1] + slot.h;
                let l = l.at(cell);
                let hover = over.is_some_and(|q| contains(cell, q));
                card::draw(&mut prims, theme, &what, &card::Paint { snap: f.snap, looks, l: &l, hover, tint: None, now: f.unix, tray: true, dated: true, chip: None }, d);
                // 长正文不出纸。
                ui.prims(std::mem::take(&mut prims));
                let n = shown.len();
                let on = picked.contains(&c.key);
                let pad = go.padding * d;
                let box_r = [cell[2] - pad - check[0], cell[1] + pad, cell[2] - pad, cell[1] + pad + check[1]];
                let go_r = [cell[2] - pad - go_w, cell[3] - pad - go_h, cell[2] - pad, cell[3] - pad];
                // 压在卡上的两样先摆：按下归它们，不算点卡。
                if on || hover {
                    ui.check(id("check").child(n), box_r, on, false);
                }
                // 还没上板的卡没有"在白板上看"。
                let go_shown = hover && c.inst.is_some();
                if go_shown {
                    ui.button(id("go").child(n), go_r, Some(Icon::Locate), "在白板上看", Flags::default());
                }
                ui.cursor_over(cell, Cursor::Arrow);
                ui.hit(id("card").child(n), cell, "inbox_card", Flags::default(), Cursor::Arrow);
                if on && hover && f.input.pressed && !over.is_some_and(|q| contains(box_r, q) || (go_shown && contains(go_r, q))) {
                    *drag = over.map(|from| Drag { press: crate::press::Press::at(from), over: None });
                }
                shown.push(*c);
            }
        });
    }

    /// 勾了卡才出的一行：几张、移到…、做成闪卡、取消选择。
    fn draw_acts(&self, ui: &mut Ui, f: &PageIn, r: Rect) {
        let (theme, d) = (f.theme, f.dpr);
        let s = theme.ui_style("board_list_act", &[]);
        let (w, gap, count_w) = (s.size[0] * d, s.padding * d, theme.ui_style("board_list_count", &[]).size[0] * d);
        let h = ui.size("button")[1].min(r[3] - r[1]);
        let y = (r[1] + r[3] - h) / 2.0;
        ui.label([r[0], y, r[0] + count_w, y + h], &format!("已选 {} 张", self.picked.len()), "board_list_count");
        let mut x = r[0] + count_w;
        for (name, icon, text) in [("move", Icon::FolderMove, "移到…"), ("flash", Icon::Cards, "做成闪卡"), ("none", Icon::Close, "取消选择")] {
            ui.button(id(name), [x, y, x + w, y + h], Some(icon), text, Flags::default());
            x += w + gap;
        }
    }
}
