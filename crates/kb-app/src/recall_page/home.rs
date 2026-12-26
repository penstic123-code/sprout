//! 闪卡首页（ui-redesign.md「闪卡规矩」）：顶行（标题、今日复习、＋）、左栏卡包文件夹、右栏锁定预览当前包。
//! 摆放来自 place.rs，文件夹的画法在 folder.rs，右栏卡在 floats.rs；这里管首页的悬停、预览切换和点按。拖的状态在 drag.rs，右栏换包的过渡在 transition.rs。

use std::collections::HashSet;

use kb_domain::Id;
use kb_scene::draw::{Align, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Flags, Icon, Ui, geom::contains};

use super::{
    Marquee, Recall, folder, floats, grid, id,
    data::{Card, Deck, SourceGroup, WITHINS, Within},
    drag::{DragCard, DragDeck, DragSource, draw_drop_ring},
    place::Places,
};
use crate::{layers::COVER, overlays::PageIn, paint};

/// 这一帧首页里谁要开右键菜单（帧末统一开，免得和画的过程争着借 self）。
#[derive(Default)]
pub struct Asked {
    pub card: Option<(Rect, Card)>,
    pub deck: Option<(Rect, Deck)>,
    pub source: Option<(Rect, SourceGroup)>,
}

impl Recall {
    /// 右栏现在预览的卡包：悬停 / 锁定的那一包，没有就是「未分类」；数据还没到是 None。
    fn preview_deck(&self, shown: &[Deck]) -> Option<Deck> {
        self.preview.and_then(|did| shown.iter().find(|d| d.key == Some(did)).cloned()).or_else(|| self.decks.get(None).cloned())
    }

    /// 画首页一帧；返回还有没有动画在跑。
    pub(super) fn frame_home(&mut self, ui: &mut Ui, f: &PageIn, shown: &[Deck], p: &Places, ask: &mut Asked) -> bool {
        let (theme, d) = (f.theme, f.dpr);
        let mut busy = false;
        self.head_row(ui, f, p);

        // 正在拖时先推进拖的状态，让左侧文件夹在当前帧就能亮出“可以放”。AI 草稿只占右栏，左栏仍可直接使用。
        let active = (!self.menu_open() && !self.modal_open()).then_some(f.pointer).flatten();
        let (dragging_card, moving, dragging_source) = self.advance_drags(f, active);
        // 拖着的文件夹能放进哪几包，按快照版本缓存规则。
        let rules = moving.map(|m| (m, self.rules(f.snap)));
        self.hold_grab(ui, f, dragging_card || moving.is_some() || dragging_source);
        let card_from = self.drag_card.as_ref().filter(|_| dragging_card).map(|dc| dc.from_deck);

        // 左栏文件夹（仅真实卡包，不含未分类）：悬停预览对应卡包，单击进卡包，右键改名/换封面/换色/删除。
        let over_folders = active.filter(|q| ui.top(*q) == COVER && contains(p.folder_area, *q));
        let spec = theme.transition("hover");
        let mut hovered: Option<Id> = None;
        let mut drop_target: Option<Id> = None;
        let (lift_m, drag_deck) = (&mut self.lift, &mut self.drag_deck);
        ui.scroll(id("folders_scroll"), p.folder_area, p.folder_content, |ui, top| {
            let mut out = Vec::new();
            for (i, (k, base)) in shown.iter().zip(&p.folders).enumerate() {
                let r = [base[0], base[1] - top, base[2], base[3] - top];
                let on = over_folders.is_some_and(|q| contains(r, q));
                if on && let Some(did) = k.key {
                    hovered = Some(did);
                    let takes_card = card_from.is_some_and(|from| from != Some(did));
                    let takes_deck = rules.as_ref().is_some_and(|(m, r)| super::mover::movable(r, *m, Some(did)));
                    if takes_card || takes_deck || dragging_source {
                        drop_target = Some(did);
                    }
                    if f.input.pressed
                        && drag_deck.is_none()
                        && let Some(pt) = over_folders
                    {
                        *drag_deck = Some(DragDeck::press(k, pt, r));
                    }
                }
                // 文件夹的浮起由下面的 lift 轨道管（拖卡进来时也要抬）。
                ui.hit(id("folder").child(i), r, "recall_folder", Flags::default(), Cursor::Hand);
                if !dragging_card && moving.is_none() && !dragging_source && f.input.context && on && k.key.is_some() {
                    let pt = over_folders.unwrap_or([r[0], r[1]]);
                    ask.deck = Some(([pt[0], pt[1], pt[0], pt[1]], k.clone()));
                }
                let key = id("lift").child(i).0;
                let is_drop = drop_target.is_some() && drop_target == k.key;
                let lift = lift_m.drive(key, if on || is_drop { 1.0 } else { 0.0 }, spec, f.now);
                folder::draw(&mut out, theme, k, r, lift, is_drop, d);
            }
            ui.prims(out);
        });
        if dragging_source && over_folders.is_some() && drop_target.is_none() {
            let pad = theme.ui_style("recall_drop", &[]).padding * d * 2.0;
            let ring = [p.folder_area[0] + pad, p.folder_area[1] + pad, p.folder_area[2] - pad, p.folder_area[3] - pad];
            let color = self.decks.get(None).map_or("", |k| k.color.as_str());
            let mut out = Vec::new();
            draw_drop_ring(&mut out, theme, ring, theme.ui_style("recall_folder", &[]).radius * d, color, d);
            ui.prims(out);
        }
        self.hover = hovered.map(Some);
        if f.input.pressed && over_folders.is_some() && hovered.is_none() && !self.press_mods.0 && !self.press_mods.1 && !self.mods.0 && !self.mods.1 && !f.input.shift {
            self.selected_cards.clear();
            self.last_card = None;
        }
        self.finish_drags(f, drop_target, over_folders.is_some());

        // 右栏预览切换：拖拽过程中冻结右栏来源；平时默认展示「未分类」，移到左侧卡包时切到该卡包，移回空白处防抖后平滑退回。
        let prev_preview = self.preview;
        if self.drag_card.is_none() && moving.is_none() && !dragging_source {
            if let Some(did) = hovered {
                self.preview = Some(did);
                self.leave_at = None;
            } else if active.is_some_and(|q| contains(p.side, q)) {
                self.leave_at = None;
            } else if self.preview.is_some() {
                let blank_click = f.input.pressed && over_folders.is_some();
                let since = *self.leave_at.get_or_insert(f.now);
                if blank_click || f.now - since >= theme.recall.home.leave_grace as f64 {
                    self.preview = None;
                    self.leave_at = None;
                } else {
                    busy = true;
                }
            }
        }
        if self.preview.is_some_and(|did| !shown.iter().any(|d| d.key == Some(did))) {
            self.preview = None;
        }
        if self.preview != prev_preview {
            self.selected_cards.clear();
            self.last_card = None;
        }

        self.suggest_chip = None;
        if self.suggest_open && self.suggest_list(ui, f, p.side) {
            self.float_deck = None;
            self.home_sources.clear();
        } else if let Some(deck) = self.preview_deck(shown) {
            busy |= self.side_pane(ui, f, p, &deck, active, ask);
        }
        self.draw_ghosts(ui, f);
        busy | self.lift.sweep()
    }

    /// 顶行：左标题，右边「今日复习 N」和 ＋，都在这一行里竖着居中。
    fn head_row(&mut self, ui: &mut Ui, f: &PageIn, p: &Places) {
        let (theme, d) = (f.theme, f.dpr);
        let page = theme.ui_style("recall", &[]);
        self.plus_rect = p.plus;
        let mut out = Vec::new();
        paint::text(&mut out, theme, [p.title[0], paint::mid_y(p.title, &page.title, d)], p.title[2] - p.title[0], "闪卡", &page.title, d, Align::Start);
        ui.prims(out);
        ui.icon_button_as(id("plus"), p.plus, Icon::Plus, "recall_plus", Flags::default());
        // 今日复习：跨包连着复习所有到期卡和新卡；没有可学的就灰着。
        let ready = self.decks.ready_total();
        let label = format!("今日复习 {ready}");
        let gap = theme.ui_style("recall_filter", &[]).size[0] * d;
        let (w, h) = (grid::button_width(ui, theme, &mut self.measure, "recall_start", &label, d), theme.ui_style("recall_start", &[]).size[1] * d);
        let mid = (p.plus[1] + p.plus[3]) / 2.0;
        let r = [p.plus[0] - gap - w, mid - h / 2.0, p.plus[0] - gap, mid + h / 2.0];
        ui.button_as(id("today"), r, Some(Icon::Play), &label, "recall_start", Flags { disabled: ready == 0, ..Flags::default() });
    }

    /// 右栏：头行（点进卡包、「未分类」小钮）、未分类的时间筛选条与来源叠条、浮着的卡（点开编辑、多选、右键、按下起拖）、换包过渡。
    fn side_pane(&mut self, ui: &mut Ui, f: &PageIn, p: &Places, deck: &Deck, active: Option<[f32; 2]>, ask: &mut Asked) -> bool {
        let (theme, d) = (f.theme, f.dpr);
        let home = &theme.recall.home;
        let side_style = theme.ui_style("recall_side", &[]);
        let band = side_style.band * d;
        let inbox = deck.key.is_none();
        let within = if inbox { self.time_range } else { Within::All };
        self.want(deck.key, 0, within);
        let sources: Vec<SourceGroup> = if inbox { self.sources.get(&(None, 0, within)).cloned().unwrap_or_default() } else { Vec::new() };
        let source_rects = if inbox { self.source_chip_rects(ui, theme, p, band, &sources, d) } else { Vec::new() };
        let mut cards: Vec<Card> = self.cards.get(&(deck.key, 0, within)).cloned().unwrap_or_default();
        if inbox
            && let Some(key) = self.selected_source.as_deref()
            && let Some(group) = sources.iter().find(|g| g.key == key)
        {
            let set: HashSet<Id> = group.nodes.iter().copied().collect();
            cards.retain(|c| set.contains(&c.node));
        }
        // 未分类在头行下面多一条时间筛选和来源叠条，卡往下让出一截。
        let extra_top = if !inbox {
            0.0
        } else if let Some(last) = source_rects.last() {
            last[3] - (p.side[1] + band) + home.chip_gap * d
        } else {
            home.chip_room * d
        };
        let (spots, _) = floats::layout(theme, deck, &cards, p.side, extra_top, d);

        let mut head_out = Vec::new();
        let back_w = if inbox { self.suggest_chip(ui, f, spots.head) } else { home.back[0] * d };
        floats::draw_head(&mut head_out, theme, deck, [p.side[0], p.side[1], p.side[2] - back_w, p.side[3]], d);
        let head_hit = [spots.head[0], spots.head[1], (spots.head[2] - back_w).max(spots.head[0]), spots.head[3]];
        ui.button_as(id("float_head"), head_hit, None, "", "hit_row", Flags::default());
        ui.prims(head_out);
        let mut unclass_rect = None;
        if !inbox {
            let bh = home.back[1] * d;
            let by = spots.head[1] + (band - bh) / 2.0;
            let br = [spots.head[2] - back_w + home.back[2] * d, by, spots.head[2], by + bh];
            ui.button_as(id("float_unclassified"), br, None, "未分类", "recall_filter", Flags::default());
            unclass_rect = Some(br);
        }
        let over_side = active.filter(|q| ui.top(*q) == COVER && contains(p.side, *q));
        let mut on_chrome = over_side.is_some_and(|pt| contains(spots.head, pt) || unclass_rect.is_some_and(|br| contains(br, pt)));
        if inbox {
            on_chrome |= self.time_chips(ui, f, p, band, over_side);
            for (i, (src, &r)) in sources.iter().zip(&source_rects).enumerate() {
                let label = format!("{} {}", src.title, src.nodes.len());
                let selected = self.selected_source.as_deref() == Some(src.key.as_str());
                ui.button_as(id("home_source").child(i), r, Some(super::source_icon(&src.kind)), &label, "recall_filter", Flags { selected, ..Flags::default() });
                if let Some(pt) = over_side.filter(|pt| contains(r, *pt)) {
                    on_chrome = true;
                    if f.input.pressed && self.drag_source.is_none() {
                        self.drag_source = Some(DragSource::press(src, pt, r));
                    } else if f.input.context {
                        ask.source = Some(([pt[0], pt[1], pt[0], pt[1]], src.clone()));
                    }
                }
            }
        }
        self.home_sources = sources;

        // 右栏卡片点按 / 多选 / 右键 / 按下起拖。
        let mut hot = Vec::with_capacity(spots.cards.len());
        let mut hit_card = false;
        for (i, &(r, _)) in spots.cards.iter().enumerate() {
            hot.push(ui.hit(id("float_card").child(i), r, "recall_float", Flags::default(), Cursor::Arrow));
            let (Some(pt), Some(card)) = (over_side.filter(|pt| contains(r, *pt)), cards.get(i)) else { continue };
            hit_card = true;
            if f.input.pressed && self.drag_card.is_none() {
                let nodes = self.drag_nodes(card.node);
                self.drag_card = Some(DragCard::press(card, nodes, &deck.color, deck.key, pt, r));
            } else if f.input.context {
                ask.card = Some(([pt[0], pt[1], pt[0], pt[1]], card.clone()));
            }
        }
        // 右栏空白处：点击清空多选，按下拖动框选卡片。
        if f.input.pressed
            && !on_chrome
            && !hit_card
            && self.drag_card.is_none()
            && self.drag_deck.is_none()
            && self.drag_source.is_none()
            && self.marquee.is_none()
            && let Some(pt) = over_side
        {
            let (ctrl, shift) = (self.press_mods.0 || self.mods.0, self.press_mods.1 || self.mods.1 || f.input.shift);
            let base = if ctrl || shift { self.selected_cards.clone() } else { HashSet::new() };
            self.marquee = Some(Marquee { start: pt, now: pt, base, moved: false });
        }
        if let Some(mut m) = self.marquee.take() {
            if f.input.down {
                if let Some(pt) = f.pointer {
                    m.now = [pt[0].clamp(p.side[0], p.side[2]), pt[1].clamp(p.side[1], p.side[3])];
                }
                if crate::press::beyond(m.start, m.now, theme, d) {
                    m.moved = true;
                }
                if m.moved {
                    self.suppress_click = true;
                    let mr = m.rect();
                    self.selected_cards = m.base.clone();
                    for &(r, nid) in &spots.cards {
                        if kb_scene::draw::overlaps(r, mr, 0.0) {
                            self.selected_cards.insert(nid);
                        }
                    }
                }
                self.marquee = Some(m);
            } else if m.moved {
                self.suppress_click = true;
                if self.last_card.is_none_or(|cid| !self.selected_cards.contains(&cid)) {
                    self.last_card = self.selected_cards.iter().next().copied();
                }
            } else {
                self.selected_cards = m.base;
                if self.selected_cards.is_empty() {
                    self.last_card = None;
                }
            }
        }
        self.float_deck = Some(deck.key);
        #[cfg(feature = "shots")]
        { self.first_preview = spots.cards.first().map(|(r, _)| *r); }
        self.float_nodes = spots.cards.into_iter().map(|(_, nid)| nid).collect();

        let dragging_nodes: Vec<Id> = self.drag_card.as_ref().filter(|dc| dc.dragging).map(|dc| dc.nodes.clone()).unwrap_or_default();
        let mut cur = Vec::new();
        floats::draw_cards(&mut cur, theme, deck, &cards, p.side, extra_top, &dragging_nodes, &self.selected_cards, &hot, f.unix, d);
        let clip = [p.side[0] - home.clip[0] * d, p.side[1] + band, f.area[2] + home.clip[1] * d, p.side[3]];
        let (prims, busy) = self.switch.play(theme, (deck.key, within), cur, !dragging_nodes.is_empty(), clip, f.now, d);
        ui.prims(prims);
        if let Some(mr) = self.marquee.as_ref().filter(|m| m.moved).map(Marquee::rect) {
            let rect = [mr[0].max(p.side[0]), mr[1].max(p.side[1]), mr[2].min(p.side[2]), mr[3].min(p.side[3])];
            if rect[2] > rect[0] && rect[3] > rect[1] {
                let mut out = vec![kb_scene::draw::Prim::Fill { rect, radius: 0.0, corner: 1.0, color: theme.edit.marquee_fill.0 }];
                let mq = &theme.edit.marquee;
                kb_scene::pencil::ring(&mut out, rect, 0.0, 1.0, mq.color.0, mq.width * d);
                ui.prims(out);
            }
        }
        busy | self.marquee.is_some()
    }

    fn source_chip_rects(&self, ui: &mut Ui, theme: &Theme, p: &Places, band: f32, sources: &[SourceGroup], d: f32) -> Vec<Rect> {
        let home = &theme.recall.home;
        let max_w = (p.side[2] - p.side[0]).max(0.0);
        let mut x = p.side[0];
        let mut y = p.side[1] + band + home.chip_room * d;
        sources
            .iter()
            .map(|src| {
                let label = format!("{} {}", src.title, src.nodes.len());
                let w = ui.labelled_width("recall_filter", &label).min(max_w);
                if x > p.side[0] && x + w > p.side[2] {
                    x = p.side[0];
                    y += home.chip_h * d + home.chip_gap * d;
                }
                let r = [x, y, x + w, y + home.chip_h * d];
                x += w + home.chip_gap * d;
                r
            })
            .collect()
    }

    /// 未分类顶上的时间筛选条：全部 / 今天 / 近7天 / 近30天；返回 `over_side` 是否落在其上。
    fn time_chips(&mut self, ui: &mut Ui, f: &PageIn, p: &Places, band: f32, over_side: Option<[f32; 2]>) -> bool {
        let (theme, d) = (f.theme, f.dpr);
        let home = &theme.recall.home;
        let chip_style = theme.ui_style("recall_filter", &[]);
        let y = p.side[1] + band + home.chip_top * d;
        let mut x = p.side[0];
        let mut hit = false;
        for (i, (range, label)) in WITHINS.iter().enumerate() {
            let w = paint::width(&mut self.measure, theme, label, &chip_style.body).ceil() * d + chip_style.padding * d * 2.0;
            let rc = [x, y, x + w, y + home.chip_h * d];
            ui.button_as(id("time_range").child(i), rc, None, label, "recall_filter", Flags { selected: *range == self.time_range, ..Flags::default() });
            if over_side.is_some_and(|pt| contains(rc, pt)) {
                hit = true;
            }
            x += w + home.chip_gap * d;
        }
        hit
    }
}
