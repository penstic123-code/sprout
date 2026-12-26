//! 首页的两种拖：从右栏把一张闪卡拖向左侧卡包，和把一个文件夹拖到另一个上（放进去）。
//! 只管拖的状态怎么推进、松手发什么、跟手的幽灵怎么画；谁是落点由首页摆放时告诉它（home.rs）。

use kb_domain::Id;
use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Ui};
use serde_json::json;

use super::{
    Recall, folder, floats, source_icon,
    data::{Card, Deck, DeckKey, SourceGroup},
};
use crate::{ops::Request, overlays::PageIn, paint};

/// 从右侧预览区或卡包网格拖向卡包文件夹 / 子卡包的闪卡（单张或多选成叠）。
pub struct DragCard {
    pub card: Card,
    pub nodes: Vec<Id>,
    pub color: String,
    pub from_deck: DeckKey,
    pub start: [f32; 2],
    pub grab: [f32; 2],
    pub size: [f32; 2],
    pub dragging: bool,
}

/// 首页里拖着的一个文件夹（拖到另一个上 = 放进去）。
pub struct DragDeck {
    pub deck: Deck,
    pub start: [f32; 2],
    pub grab: [f32; 2],
    pub size: [f32; 2],
    pub dragging: bool,
}

/// 首页右栏拖着的一叠自动来源（放到左栏文件夹上 = 建为子卡包，放到左栏空白 = 建为顶层卡包）。
pub struct DragSource {
    pub group: SourceGroup,
    pub start: [f32; 2],
    pub grab: [f32; 2],
    pub size: [f32; 2],
    pub dragging: bool,
}

impl DragCard {
    /// 按下一张卡（单张或已选整叠）：记下起点和抓在卡的哪里，拖过手抖门槛才算拖。
    pub fn press(card: &Card, nodes: Vec<Id>, color: &str, from_deck: DeckKey, pt: [f32; 2], r: Rect) -> Self {
        Self { card: card.clone(), nodes, color: color.into(), from_deck, start: pt, grab: [pt[0] - r[0], pt[1] - r[1]], size: [r[2] - r[0], r[3] - r[1]], dragging: false }
    }
}

impl DragDeck {
    pub fn press(deck: &Deck, pt: [f32; 2], r: Rect) -> Self {
        Self { deck: deck.clone(), start: pt, grab: [pt[0] - r[0], pt[1] - r[1]], size: [r[2] - r[0], r[3] - r[1]], dragging: false }
    }
}

impl DragSource {
    pub fn press(group: &SourceGroup, pt: [f32; 2], r: Rect) -> Self {
        Self { group: group.clone(), start: pt, grab: [pt[0] - r[0], pt[1] - r[1]], size: [r[2] - r[0], r[3] - r[1]], dragging: false }
    }
}

/// 拖拽悬停在可放置目标外沿的高亮圈（文件夹空白区、子卡包钮、返回钮共用）。
pub(super) fn draw_drop_ring(out: &mut Vec<Prim>, theme: &Theme, r: Rect, radius: f32, color: &str, d: f32) {
    let accent = paint::style(theme, &["recall_meter"], Some(color)).fill;
    let drop = theme.ui_style("recall_drop", &[]);
    let pad = drop.padding * d;
    let ring = [r[0] - pad, r[1] - pad, r[2] + pad, r[3] + pad];
    let pen = kb_scene::pencil::Pen { pencil: &theme.pencil, color: accent.0, width: drop.band * d, dpr: d, seed: 0 };
    pen.border(out, ring, radius + pad, d, false, [0.0, 0.0]);
}

impl Recall {
    /// 推进拖的状态（先于左栏摆放，让文件夹这一帧就能亮出“可以放”）：按住并拖过门槛才算拖着。
    /// 返回（正在拖卡、正在拖的文件夹的 id、正在拖自动来源叠）。
    pub(crate) fn cancel_drag(&mut self) -> bool {
        if self.drag_card.is_none() && self.drag_deck.is_none() && self.drag_source.is_none() { return false; }
        (self.drag_card, self.drag_deck, self.drag_source) = (None, None, None);
        self.suppress_click = true;
        true
    }

    pub(crate) fn carrying(&self) -> bool {
        self.drag_card.as_ref().is_some_and(|d| d.dragging)
    }

    pub(super) fn advance_drags(&mut self, f: &PageIn, active: Option<[f32; 2]>) -> (bool, Option<Id>, bool) {
        let (theme, d) = (f.theme, f.dpr);
        let beyond = |start, pt| (f.input.down || f.input.released) && crate::press::beyond(start, pt, theme, d);
        if let (Some(dc), Some(pt)) = (self.drag_card.as_mut(), active)
            && beyond(dc.start, pt)
        {
            dc.dragging = true;
        }
        if let (Some(dd), Some(pt)) = (self.drag_deck.as_mut(), active)
            && beyond(dd.start, pt)
        {
            dd.dragging = true;
        }
        if let (Some(ds), Some(pt)) = (self.drag_source.as_mut(), active)
            && beyond(ds.start, pt)
        {
            ds.dragging = true;
        }
        let card = self.drag_card.as_ref().is_some_and(|dc| dc.dragging);
        let deck = self.drag_deck.as_ref().filter(|dd| dd.dragging).and_then(|dd| dd.deck.key);
        let source = self.drag_source.as_ref().is_some_and(|ds| ds.dragging);
        (card, deck, source)
    }

    /// 松手：拖着的卡 / 文件夹 / 来源叠放进落点那一包（没有落点就什么也不发），并吞掉紧随其后的点击。
    pub(super) fn finish_drags(&mut self, f: &PageIn, drop_target: Option<Id>, over_folder_area: bool) {
        if f.input.down {
            return;
        }
        if !f.input.released {
            (self.drag_card, self.drag_deck, self.drag_source) = (None, None, None);
            return;
        }
        if let Some(dc) = self.drag_card.take().filter(|dc| dc.dragging) {
            self.suppress_click = true;
            if let Some(did) = drop_target {
                if self.selected_cards.contains(&dc.card.node) || dc.nodes.len() > 1 {
                    self.selected_cards.clear();
                    self.last_card = None;
                }
                self.send(Request::act("deck_move", json!({ "cards": dc.nodes, "deck": did })));
            } else if let Some(p) = f.input.pointer {
                self.effects.push(crate::overlays::Effect::DropCards(crate::cross_drop::Source::Flash, dc.nodes, p));
            }
        }
        if let Some(dd) = self.drag_deck.take().filter(|dd| dd.dragging) {
            self.suppress_click = true;
            if let (Some(from), Some(to)) = (dd.deck.key, drop_target) {
                self.send(Request::act("deck_move", json!({ "move_deck": from, "deck": to })));
            }
        }
        if let Some(ds) = self.drag_source.take().filter(|ds| ds.dragging) {
            self.suppress_click = true;
            if let Some(did) = drop_target {
                if self.selected_source.as_deref() == Some(ds.group.key.as_str()) {
                    self.selected_source = None;
                }
                if self.decks.get(Some(did)).is_some_and(|d| d.title.trim() == ds.group.title.trim()) {
                    self.send(Request::act("deck_move", json!({ "cards": ds.group.nodes, "deck": did })));
                } else {
                    self.send(Request::act("deck_create", json!({ "title": ds.group.title, "parent": did, "cards": ds.group.nodes })));
                }
            } else if over_folder_area {
                if self.selected_source.as_deref() == Some(ds.group.key.as_str()) {
                    self.selected_source = None;
                }
                let existing = self.decks.top().find(|d| d.key.is_some() && d.title.trim() == ds.group.title.trim()).and_then(|d| d.key);
                if let Some(existing) = existing {
                    self.send(Request::act("deck_move", json!({ "cards": ds.group.nodes, "deck": existing })));
                } else {
                    self.send(Request::act("deck_create", json!({ "title": ds.group.title, "cards": ds.group.nodes })));
                }
            }
        }
    }

    /// 跟着指针走的幽灵：拖着的闪卡（歪一点，多选成叠画在后面）、缩小半透明的文件夹、来源叠胶囊。画在最上层。
    pub(super) fn draw_ghosts(&self, ui: &mut Ui, f: &PageIn) {
        let (theme, d) = (f.theme, f.dpr);
        let Some(pt) = f.input.pointer else { return };
        if let Some(dc) = self.drag_card.as_ref().filter(|dc| dc.dragging) {
            let at = [pt[0] - dc.grab[0], pt[1] - dc.grab[1]];
            let r = [at[0], at[1], at[0] + dc.size[0], at[1] + dc.size[1]];
            let center = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
            let style = paint::style(theme, &["recall_float"], Some(&dc.color));
            let mut ghost = Vec::new();
            let layers = dc.nodes.len().saturating_sub(1).min(2);
            let step = theme.recall.home.chip_gap * d;
            for k in (1..=layers).rev() {
                let off = step * k as f32;
                let sr = [r[0] + off, r[1] + off, r[2] + off, r[3] + off];
                ghost.push(Prim::Turn { center, angle: -style.band.to_radians() * 0.5 });
                paint::sheet(&mut ghost, sr, &style, d);
                ghost.push(Prim::Unturn);
            }
            floats::draw_one(&mut ghost, theme, &style, &dc.card, r, center, -0.04, f.unix, d);
            crate::cross_drop::ghost(ui, f, pt, ghost);
        }
        if let Some(dd) = self.drag_deck.as_ref().filter(|dd| dd.dragging) {
            let ghost = theme.ui_style("recall_deck_ghost", &[]);
            let k = ghost.scale;
            let at = [pt[0] - dd.grab[0] * k, pt[1] - dd.grab[1] * k];
            // 画在原点、整组缩放挪过去；clip 按变换前的坐标，四边放出一圈给影子。
            let [w, h] = dd.size;
            let mut out = vec![Prim::Layer { clip: [-w, -h, w * 2.0, h * 2.0], alpha: ghost.opacity, transform: [k, 0.0, 0.0, k, at[0], at[1]] }];
            folder::draw(&mut out, theme, &dd.deck, [0.0, 0.0, w, h], 0.0, false, d);
            out.push(Prim::Unlayer);
            ui.prims(out);
        }
        if let Some(ds) = self.drag_source.as_ref().filter(|ds| ds.dragging) {
            let ghost = theme.ui_style("recall_drag", &[]);
            let st = paint::style(theme, &["recall_filter"], None);
            let at = [pt[0] - ds.grab[0], pt[1] - ds.grab[1]];
            let r = [at[0], at[1], at[0] + ds.size[0], at[1] + ds.size[1]];
            let m = ghost.band * d;
            let clip = [r[0] - m, r[1] - m, r[2] + m, r[3] + m];
            let mut out = vec![Prim::Layer { clip, alpha: ghost.opacity, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] }];
            paint::sheet(&mut out, r, &st, d);
            let label = format!("{} {}", ds.group.title, ds.group.nodes.len());
            let pad = st.padding * d;
            let side = ui.size("icon")[0];
            if let Some(doodle) = theme.doodle.get(source_icon(&ds.group.kind).doodle()) {
                let ink = kb_scene::doodle::Ink { ink: st.title.color.0, paper: st.title.color.0, tint: None, width: theme.ui_style("icon", &[]).stroke.width * d };
                let iy = (r[1] + r[3] - side) / 2.0;
                kb_scene::doodle::paint(&mut out, doodle, [r[0] + pad, iy], side, &ink);
            }
            let tx = r[0] + pad + side + pad * 0.5;
            paint::text(&mut out, theme, [tx, paint::mid_y(r, &st.title, d)], (r[2] - pad - tx).max(0.0), &label, &st.title, d, Align::Start);
            out.push(Prim::Unlayer);
            ui.prims(out);
        }
    }

    /// 拖着东西且按着：握拳光标。
    pub(super) fn hold_grab(&self, ui: &mut Ui, f: &PageIn, dragging: bool) {
        if dragging && f.input.down {
            ui.cursor_hold(Cursor::Grabbing);
        }
    }
}
