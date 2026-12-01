//! 首页的两种拖：从右栏把一张闪卡拖向左侧卡包，和把一个文件夹拖到另一个上（放进去）。
//! 只管拖的状态怎么推进、松手发什么、跟手的幽灵怎么画；谁是落点由首页摆放时告诉它（home.rs）。

use kb_domain::Id;
use kb_scene::draw::{Prim, Rect};
use kb_ui::{Cursor, Ui};
use serde_json::json;

use super::{
    Recall, folder, floats,
    data::{Card, Deck, DeckKey},
};
use crate::{ops::Request, overlays::PageIn, paint};

/// 从右侧预览区拖向左侧卡包文件夹的一张闪卡。
pub struct DragCard {
    pub card: Card,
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

impl DragCard {
    /// 按下右栏一张卡：记下起点和抓在卡的哪里，拖过手抖门槛才算拖。
    pub fn press(card: &Card, color: &str, from_deck: DeckKey, pt: [f32; 2], r: Rect) -> Self {
        Self { card: card.clone(), color: color.into(), from_deck, start: pt, grab: [pt[0] - r[0], pt[1] - r[1]], size: [r[2] - r[0], r[3] - r[1]], dragging: false }
    }
}

impl DragDeck {
    pub fn press(deck: &Deck, pt: [f32; 2], r: Rect) -> Self {
        Self { deck: deck.clone(), start: pt, grab: [pt[0] - r[0], pt[1] - r[1]], size: [r[2] - r[0], r[3] - r[1]], dragging: false }
    }
}

impl Recall {
    /// 推进拖的状态（先于左栏摆放，让文件夹这一帧就能亮出“可以放”）：按住并拖过门槛才算拖着。
    /// 返回（正在拖卡、正在拖的文件夹的 id）。
    pub(super) fn advance_drags(&mut self, f: &PageIn, active: Option<[f32; 2]>) -> (bool, Option<Id>) {
        let (theme, d) = (f.theme, f.dpr);
        let beyond = |start, pt| f.input.down && crate::press::beyond(start, pt, theme, d);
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
        let card = self.drag_card.as_ref().is_some_and(|dc| dc.dragging);
        let deck = self.drag_deck.as_ref().filter(|dd| dd.dragging).and_then(|dd| dd.deck.key);
        (card, deck)
    }

    /// 松手：拖着的卡 / 文件夹放进落点那一包（没有落点就什么也不发），并吞掉紧随其后的点击。
    pub(super) fn finish_drags(&mut self, f: &PageIn, drop_target: Option<Id>) {
        if f.input.down {
            return;
        }
        if let Some(dc) = self.drag_card.take().filter(|dc| dc.dragging) {
            self.suppress_click = true;
            if let Some(did) = drop_target {
                self.send(Request::Act("deck_move", json!({ "cards": [dc.card.node], "deck": did })));
            }
        }
        if let Some(dd) = self.drag_deck.take().filter(|dd| dd.dragging) {
            self.suppress_click = true;
            if let (Some(from), Some(to)) = (dd.deck.key, drop_target) {
                self.send(Request::Act("deck_move", json!({ "move_deck": from, "deck": to })));
            }
        }
    }

    /// 跟着指针走的幽灵：拖着的闪卡（歪一点）、缩小半透明的文件夹（好看清底下指着哪一包）。画在最上层。
    pub(super) fn draw_ghosts(&self, ui: &mut Ui, f: &PageIn) {
        let (theme, d) = (f.theme, f.dpr);
        let Some(pt) = f.pointer else { return };
        if let Some(dc) = self.drag_card.as_ref().filter(|dc| dc.dragging) {
            let at = [pt[0] - dc.grab[0], pt[1] - dc.grab[1]];
            let r = [at[0], at[1], at[0] + dc.size[0], at[1] + dc.size[1]];
            let center = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
            let style = paint::style(theme, &["recall_float"], Some(&dc.color));
            let mut ghost = Vec::new();
            floats::draw_one(&mut ghost, theme, &style, &dc.card, r, center, -0.04, f.unix, d);
            ui.prims(ghost);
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
    }

    /// 拖着东西且按着：握拳光标。
    pub(super) fn hold_grab(&self, ui: &mut Ui, f: &PageIn, dragging: bool) {
        if dragging && f.input.down {
            ui.cursor_hold(Cursor::Grabbing);
        }
    }
}
