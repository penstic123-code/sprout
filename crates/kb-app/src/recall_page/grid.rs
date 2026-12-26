//! 卡包里：顶上返回钮 + 卡包名（普通包点名字可改名）+ 右侧「⋯」、「＋」、「开始复习」；
//! 哪一层卡包下面有子卡包就多一排（点进去，右键管理），再下面直接是卡片网格：左键点卡打开编辑，右键编辑、移到别的卡包或取消闪卡。
//! 「⋯」和「＋」里有什么（含筛选、排序）在 mod.rs 的菜单里，这里只画钮、交出锚点。

use std::collections::HashSet;

use kb_domain::{Id, recall::State};
use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Flags, Icon, Input, Ui, geom::contains};

use crate::{layers::COVER, measure::Measure, paint::{self, sheet, text, width}};

use super::{
    data::{Card, Deck, SourceGroup},
    drag::draw_drop_ring,
    floats::{dot, state_word},
    id,
    place::Places,
    source_icon,
};

/// 筛选（「⋯」菜单里选）：全部 / 新 / 学习中 / 记住了 / 到期。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    New,
    Learning,
    Remembered,
    Due,
}

pub const FILTERS: [(Filter, &str); 5] = [(Filter::All, "全部"), (Filter::New, "新"), (Filter::Learning, "学习中"), (Filter::Remembered, "记住了"), (Filter::Due, "到期")];

impl Filter {
    pub fn keeps(self, c: &Card, now: i64) -> bool {
        match self {
            Filter::All => true,
            Filter::New => c.state == State::New,
            Filter::Learning => c.state == State::Learning,
            Filter::Remembered => c.state == State::Remembered,
            Filter::Due => c.is_due(now),
        }
    }
}

/// 排序的两档（`deck_cards` 的 sort）：到期先后 / 创建时间。
pub const SORTS: [(&str, &str); 2] = [("due", "到期先后"), ("created", "创建时间")];

pub struct View<'a> {
    pub deck: &'a Deck,
    /// 这个包的子卡包（和 `Places::subs` 同序）。
    pub subs: &'a [Deck],
    /// 未分类里的自动来源叠（`deck.key.is_none()` 时铺进 `Places::subs`）。
    pub sources: &'a [SourceGroup],
    pub selected_source: Option<&'a str>,
    pub selected_cards: &'a HashSet<Id>,
    pub dragging_nodes: &'a [Id],
    pub dragging_card: bool,
    pub marquee: Option<Rect>,
    /// 已按排序和筛选挑好的卡。
    pub cards: &'a [Card],
    pub now: i64,
    pub input: &'a Input,
    pub pointer: Option<[f32; 2]>,
}

/// 画完一帧后交给 mod.rs 的锚点和右键命中。
pub struct Drawn {
    /// 顶栏「⋯」「＋」钮的矩形（两个菜单的锚点）。
    pub more: Rect,
    pub plus: Rect,
    /// 这一帧右键点到了第几个子卡包或来源叠。
    pub right_sub: Option<usize>,
    pub right_source: Option<usize>,
    /// 这一帧右键点到了网格里第几张卡（及其屏幕矩形）。
    pub right_card: Option<(Rect, usize)>,
    /// 拖拽闪卡悬停到的放置目标（子卡包或返回上一层）。
    pub drop_target: Option<Id>,
    pub pressed_card: Option<(usize, Rect)>,
    pub pressed_empty: bool,
    pub scroll_top: f32,
}

/// 带图标的钮多宽：字 + 图标位 + 左右内边距，不窄于部件最小宽（物理像素）。
pub(super) fn button_width(ui: &Ui, theme: &Theme, m: &mut Measure, part: &str, label: &str, d: f32) -> f32 {
    let s = theme.ui_style(part, &[]);
    (width(m, theme, label, &s.title).ceil() * d + ui.size("icon")[0] * 2.0 + s.padding * 2.0 * d).max(s.size[0] * d)
}

/// 子卡包那一排每个钮的宽；一个子卡包都没有就是空的，整排不出现。
pub fn sub_widths(ui: &Ui, theme: &Theme, m: &mut Measure, subs: &[Deck], d: f32) -> Vec<f32> {
    subs.iter().map(|k| button_width(ui, theme, m, "button", &k.title, d)).collect()
}

/// 未分类里自动来源叠那一排每个胶囊的宽。
pub fn source_widths(ui: &Ui, theme: &Theme, m: &mut Measure, sources: &[SourceGroup], d: f32) -> Vec<f32> {
    sources.iter().map(|s| button_width(ui, theme, m, "button", &format!("{} {}", s.title, s.nodes.len()), d)).collect()
}

pub fn draw(ui: &mut Ui, theme: &Theme, m: &mut Measure, v: &View, p: &Places, d: f32) -> Drawn {
    let page = theme.ui_style("recall", &[]);
    let gap = theme.ui_style("recall_filter", &[]).size[0] * d;
    let mid = (p.head[1] + p.head[3]) / 2.0;

    // 顶行右侧按钮（从右往左摆）：开始复习、＋、「⋯」。
    let mut rx = p.head[2];

    let start_s = theme.ui_style("recall_start", &[]);
    let sw = button_width(ui, theme, m, "recall_start", "开始复习", d);
    let sh = start_s.size[1] * d;
    let start_r = [rx - sw, mid - sh / 2.0, rx, mid + sh / 2.0];
    ui.button_as(id("start"), start_r, Some(Icon::Play), "开始复习", "recall_start", Flags { disabled: v.deck.ready() == 0, ..Flags::default() });
    rx = start_r[0] - gap;

    let [rw, rh] = theme.ui_style("recall_plus", &[]).size.map(|v| v * d);
    let [plus, more] = [(id("deck_add"), Icon::Plus), (id("deck_more"), Icon::More)].map(|(key, icon)| {
        let r = [rx - rw, mid - rh / 2.0, rx, mid + rh / 2.0];
        ui.icon_button_as(key, r, icon, "recall_plus", Flags::default());
        rx = r[0] - gap;
        r
    });

    // 顶行左侧：返回钮 + 卡包色小签 + 名字（普通卡包点名字改名）。
    let back = theme.ui_style("recall_plus", &[]).size.map(|v| v * d);
    let back_r = [p.head[0], mid - back[1] / 2.0, p.head[0] + back[0], mid + back[1] / 2.0];
    crate::page_head::back_as(ui, theme, id("back"), back_r, "recall_plus", m);
    let mut drop_target = None;
    let mut drop_rings = Vec::new();
    if v.dragging_card && let Some(parent) = v.deck.parent && v.pointer.is_some_and(|q| contains(back_r, q)) {
        drop_target = Some(parent);
        draw_drop_ring(&mut drop_rings, theme, back_r, theme.ui_style("recall_plus", &[]).radius * d, &v.deck.color, d);
    }

    let key = paint::style(theme, &["recall_key"], Some(&v.deck.color));
    let [kw, kh] = [key.size[0] * d * 2.0, key.size[1] * d * 2.0];
    let kx = p.head[0] + back[0] + gap * 2.0;
    let x = kx + kw + gap;
    let title_w = width(m, theme, &v.deck.title, &page.title) * d;
    let title_h = page.title.line(d);
    let title_r = [x, mid - title_h / 2.0, (x + title_w).min(rx), mid + title_h / 2.0];
    if v.deck.key.is_some() && title_r[2] > title_r[0] {
        let pad = theme.ui_style("hit_row", &[]).padding * d;
        ui.button_as(id("deck_rename"), [title_r[0] - pad, title_r[1] - pad, title_r[2] + pad, title_r[3] + pad], None, "", "hit_row", Flags::default());
    }
    let mut out = Vec::new();
    out.push(Prim::Fill { rect: [kx, mid - kh / 2.0, kx + kw, mid + kh / 2.0], radius: key.radius * d, corner: 1.0, color: key.fill.0 });
    text(&mut out, theme, [x, title_r[1]], (rx - x).max(0.0), &v.deck.title, &page.title, d, Align::Start);
    ui.prims(out);

    let right = |r: Rect| v.input.context && v.pointer.is_some_and(|q| contains(r, q));
    let mut right_sub = None;
    let mut right_source = None;
    if v.deck.key.is_none() {
        for (i, (s, r)) in v.sources.iter().zip(&p.subs).enumerate() {
            let label = format!("{} {}", s.title, s.nodes.len());
            let selected = v.selected_source == Some(s.key.as_str());
            ui.button_as(id("source").child(i), *r, Some(source_icon(&s.kind)), &label, "button", Flags { selected, ..Flags::default() });
            if right(*r) {
                right_source = Some(i);
            }
        }
    } else {
        let pill_radius = theme.ui_style("button", &[]).radius * d;
        for (i, (k, r)) in v.subs.iter().zip(&p.subs).enumerate() {
            ui.button_as(id("sub").child(i), *r, Some(Icon::Book), &k.title, "button", Flags::default());
            if right(*r) {
                right_sub = Some(i);
            }
            if v.dragging_card && drop_target.is_none() && v.pointer.is_some_and(|q| contains(*r, q)) && let Some(did) = k.key {
                drop_target = Some(did);
                draw_drop_ring(&mut drop_rings, theme, *r, pill_radius, &k.color, d);
            }
        }
    }
    if !drop_rings.is_empty() {
        ui.prims(drop_rings);
    }

    // 网格：滚动区里只画屏上那几行；每张卡都可点击编辑、多选、拖入子卡包/上一层、右键管理。
    let mut right_card = None;
    let mut pressed_card = None;
    let mut pressed_empty = false;
    let mut scroll_top = 0.0;
    let over_grid = v.pointer.filter(|q| ui.top(*q) == COVER && contains(p.grid, *q));
    let right_hit = v.input.context.then_some(over_grid).flatten();
    if v.cards.is_empty() {
        // 卡包本来就空时不写字；只有筛选筛光了才写一个词。
        if v.deck.total > 0 {
            ui.empty(p.grid, "无");
        }
        if v.input.pressed && over_grid.is_some() {
            pressed_empty = true;
        }
    } else {
        let drag_style = theme.ui_style("recall_drag", &[]);
        ui.scroll(id("grid").child(v.deck.key.map_or(0, |k| k.seed() as usize)), p.grid, p.grid_content(v.cards.len()), |ui, top| {
            scroll_top = top;
            let mut out = Vec::new();
            let mut hit_card = None;
            for i in p.cards_in(top, v.cards.len()) {
                let r = p.card(i, top);
                let hot = ui.hit(id("grid_card").child(i), r, "recall_card", Flags::default(), Cursor::Arrow);
                if over_grid.is_some_and(|q| contains(r, q)) {
                    hit_card = Some((i, r));
                }
                if right_hit.is_some_and(|q| contains(r, q)) {
                    right_card = Some((r, i));
                }
                let c = &v.cards[i];
                let selected = v.selected_cards.contains(&c.node);
                if v.dragging_nodes.contains(&c.node) {
                    let bm = drag_style.band * d;
                    let clip = [r[0] - bm, r[1] - bm, r[2] + bm, r[3] + bm];
                    out.push(Prim::Layer { clip, alpha: drag_style.opacity, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] });
                    card(&mut out, theme, m, v.deck, c, r, &hot, selected, v.now, d);
                    out.push(Prim::Unlayer);
                } else {
                    card(&mut out, theme, m, v.deck, c, r, &hot, selected, v.now, d);
                }
            }
            if v.input.pressed && over_grid.is_some() {
                if let Some(hit) = hit_card {
                    pressed_card = Some(hit);
                } else {
                    pressed_empty = true;
                }
            }
            ui.prims(out);
        });
    }
    if let Some(mr) = v.marquee {
        let rect = [mr[0].max(p.grid[0]), mr[1].max(p.grid[1]), mr[2].min(p.grid[2]), mr[3].min(p.grid[3])];
        if rect[2] > rect[0] && rect[3] > rect[1] {
            let mut out = vec![Prim::Fill { rect, radius: 0.0, corner: 1.0, color: theme.edit.marquee_fill.0 }];
            let mq = &theme.edit.marquee;
            kb_scene::pencil::ring(&mut out, rect, 0.0, 1.0, mq.color.0, mq.width * d);
            ui.prims(out);
        }
    }
    Drawn { more, plus, right_sub, right_source, right_card, drop_target, pressed_card, pressed_empty, scroll_top }
}

/// 一张卡：顶上一截卡包色页签；问题居中（短问题大字，长的小一号）；左下状态点 + 下次同一行。
#[allow(clippy::too_many_arguments)]
fn card(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, deck: &Deck, c: &Card, r: Rect, hot: &kb_theme::NodeStyle, selected: bool, now: i64, d: f32) {
    let s = paint::lifted(paint::style(theme, &["recall_card"], Some(&deck.color)), hot);
    let r = paint::raised(r, &s, d);
    sheet(out, r, &s, d);
    if selected {
        let accent = paint::style(theme, &["recall_key"], Some(&deck.color)).fill.0;
        let pen = kb_scene::pencil::Pen { pencil: &theme.pencil, color: accent, width: 2.0 * d, dpr: d, seed: 0 };
        pen.border(out, r, s.radius * d, d, false, [0.0, 0.0]);
    }
    let pad = s.padding * d;
    let tab = paint::style(theme, &["recall_card_tab"], Some(&deck.color));
    let [tw, th] = tab.size.map(|v| v * d);
    let tx = r[0] + tab.padding * d;
    out.push(Prim::Fill { rect: [tx, r[1], tx + tw, r[1] + th], radius: tab.radius * d, corner: 1.0, color: tab.fill.0 });
    // 底下一行：状态点 + 下次。
    let row_h = s.minor.line(d);
    let row_y = r[3] - pad - row_h;
    let dot_size = theme.ui_style("recall_dot", &[]).size[0] * d;
    dot(out, theme, c, [r[0] + pad + dot_size, row_y + (row_h - dot_size) / 2.0], now, s.fill.0, d);
    let nx = r[0] + pad + dot_size * 2.0;
    text(out, theme, [nx, row_y], r[2] - nx - pad, &next(c, now), &s.minor, d, Align::Start);
    // 问题在页签和底行之间居中。
    let (shown, fade) = theme.shown_title(&c.question);
    let base = if shown.chars().count() <= 6 { &s.title } else { &s.body };
    let t = kb_theme::TextStyle { opacity: base.opacity * fade, ..*base };
    let avail = r[2] - r[0] - pad * 2.0;
    let lines = ((width(m, theme, shown, &t) * d / avail).ceil() as usize).clamp(1, t.max_lines.max(1.0) as usize);
    let h = lines as f32 * t.line(d);
    let (top, bottom) = (r[1] + th, row_y);
    text(out, theme, [r[0] + pad, (top + bottom - h) / 2.0], avail, shown, &t, d, Align::Center);
}

/// 下次：到期 / 新 / n 天后。
fn next(c: &Card, now: i64) -> String {
    match c.due {
        Some(t) if t > now => format!("{} 天后", (t - now + 86_399) / 86_400),
        _ => state_word(c, now).to_string(),
    }
}
