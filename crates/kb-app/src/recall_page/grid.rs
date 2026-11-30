//! 卡包里：顶上返回钮 + 卡包名（普通包点名字可改名）+ 右侧「从笔记选卡」「新建闪卡」「开始复习」和「⋯」；
//! 顶层卡包下面多一排子卡包（点进去，右键管理）和末尾的「＋ 子卡包」；
//! 再一行状态片（全部 / 新 / 学习中 / 记住了 / 到期）+ 排序（到期先后 / 创建时间）；
//! 下面卡片网格：左键点卡直接打开编辑，右键可移动卡包或取消闪卡。

use kb_domain::recall::State;
use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Flags, Icon, Input, Ui, geom::contains};

use crate::{measure::Measure, paint::{self, sheet, text, width}};

use super::{
    data::{Card, Deck},
    floats::{dot, state_word},
    id,
    place::Places,
};

/// 状态片：全部 / 新 / 学习中 / 记住了 / 到期。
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

    fn count(self, d: &Deck) -> usize {
        match self {
            Filter::All => d.total,
            Filter::New => d.new,
            Filter::Learning => d.learning,
            Filter::Remembered => d.remembered,
            Filter::Due => d.due,
        }
    }
}

/// 排序的两档（`deck_cards` 的 sort）：到期先后 / 创建时间。
pub const SORTS: [(&str, &str); 2] = [("due", "到期先后"), ("created", "创建时间")];

pub struct View<'a> {
    pub deck: &'a Deck,
    /// 这个包的子卡包（和 `Places::subs` 同序；那里多出的最后一格是新建钮）。
    pub subs: &'a [Deck],
    /// 已按排序和筛选挑好的卡。
    pub cards: &'a [Card],
    pub filter: Filter,
    pub sort: usize,
    pub now: i64,
    pub input: &'a Input,
    pub pointer: Option<[f32; 2]>,
}

/// 画完一帧后交给 mod.rs 的锚点和右键命中。
pub struct Drawn {
    /// 顶栏「⋯」钮的矩形（弹卡包菜单的锚点）。
    pub more: Option<Rect>,
    /// 这一帧右键点到了第几个子卡包。
    pub right_sub: Option<usize>,
    /// 这一帧右键点到了网格里第几张卡（及其屏幕矩形）。
    pub right_card: Option<(Rect, usize)>,
}

/// 带图标的钮多宽：字 + 图标位 + 左右内边距，不窄于部件最小宽（物理像素）。
fn button_width(ui: &Ui, theme: &Theme, m: &mut Measure, part: &str, label: &str, d: f32) -> f32 {
    let s = theme.ui_style(part, &[]);
    (width(m, theme, label, &s.title).ceil() * d + ui.size("icon")[0] * 2.0 + s.padding * 2.0 * d).max(s.size[0] * d)
}

const SUB_NEW: &str = "子卡包";

fn sub_label(deck: &Deck) -> String {
    format!("{}  {}", deck.title, deck.total)
}

/// 子卡包那一排每个钮的宽。只有顶层的真卡包有这一排（卡包最多两层）。
pub fn sub_widths(ui: &Ui, theme: &Theme, m: &mut Measure, deck: &Deck, subs: &[Deck], d: f32) -> Vec<f32> {
    if deck.key.is_none() || deck.parent.is_some() {
        return Vec::new();
    }
    let labels = subs.iter().map(sub_label).chain([SUB_NEW.to_string()]);
    labels.map(|l| button_width(ui, theme, m, "button", &l, d)).collect()
}

pub fn draw(ui: &mut Ui, theme: &Theme, m: &mut Measure, v: &View, p: &Places, d: f32) -> Drawn {
    let page = theme.ui_style("recall", &[]);
    let gap = theme.ui_style("recall_filter", &[]).size[0] * d;
    let mid = (p.head[1] + p.head[3]) / 2.0;

    // 顶行右侧按钮（从右往左摆）：开始复习、新建闪卡、从笔记选卡、普通卡包的「⋯」。
    let icon_w = ui.size("icon")[0];
    let mut rx = p.head[2];

    let start_s = theme.ui_style("recall_start", &[]);
    let ready = v.deck.ready();
    let start_label = if ready > 0 { format!("开始复习 {ready}") } else { "开始复习".into() };
    let sw = button_width(ui, theme, m, "recall_start", &start_label, d);
    let sh = start_s.size[1] * d;
    let start_r = [rx - sw, mid - sh / 2.0, rx, mid + sh / 2.0];
    ui.button_as(id("start"), start_r, Some(Icon::Play), &start_label, "recall_start", Flags { disabled: ready == 0, ..Flags::default() });
    rx = start_r[0] - gap;

    let btn_s = theme.ui_style("button", &[]);
    let bh = btn_s.size[1] * d;
    let new_label = "新建闪卡";
    let nw = button_width(ui, theme, m, "button", new_label, d);
    let new_r = [rx - nw, mid - bh / 2.0, rx, mid + bh / 2.0];
    ui.button_as(id("deck_new"), new_r, Some(Icon::Plus), new_label, "button", Flags::default());
    rx = new_r[0] - gap;

    let pick_label = "从笔记选卡";
    let pw = button_width(ui, theme, m, "button", pick_label, d);
    let pick_r = [rx - pw, mid - bh / 2.0, rx, mid + bh / 2.0];
    ui.button_as(id("deck_pick"), pick_r, Some(Icon::Pick), pick_label, "button", Flags::default());
    rx = pick_r[0] - gap;

    let more = if v.deck.key.is_some() {
        let [mw, mh] = theme.ui_style("recall_plus", &[]).size.map(|v| v * d);
        let mr = [rx - mw, mid - mh / 2.0, rx, mid + mh / 2.0];
        ui.icon_button_as(id("deck_more"), mr, Icon::More, "recall_plus", Flags::default());
        rx = mr[0] - gap;
        Some(mr)
    } else {
        None
    };

    // 顶行左侧：返回钮 + 卡包色小签 + 名字（普通卡包点名字改名）+ 张数。
    let back = theme.ui_style("recall_plus", &[]).size.map(|v| v * d);
    ui.icon_button_as(id("back"), [p.head[0], mid - back[1] / 2.0, p.head[0] + back[0], mid + back[1] / 2.0], Icon::ChevronLeft, "recall_plus", Flags::default());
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
    let side = theme.ui_style("recall_side", &[]);
    let nx = x + title_w + gap;
    if rx > nx {
        text(&mut out, theme, [nx, title_r[3] - side.minor.line(d)], rx - nx, &v.deck.total.to_string(), &side.minor, d, Align::Start);
    }
    ui.prims(out);

    let right = |r: Rect| v.input.context && v.pointer.is_some_and(|q| contains(r, q));
    let mut right_sub = None;
    for (i, (k, r)) in v.subs.iter().zip(&p.subs).enumerate() {
        ui.button_as(id("sub").child(i), *r, Some(Icon::Book), &sub_label(k), "button", Flags::default());
        if right(*r) {
            right_sub = Some(i);
        }
    }
    if let Some(r) = p.subs.get(v.subs.len()) {
        ui.button_as(id("sub_new"), *r, Some(Icon::Plus), SUB_NEW, "button", Flags::default());
    }

    // 状态片一排，右边排序（图标用时钟 History，不再用易误解的 Plus）。
    let chip = theme.ui_style("chip", &["selected"]);
    let mut cx = p.filter[0];
    for (i, (f, name)) in FILTERS.iter().enumerate() {
        let label = format!("{name} {}", f.count(v.deck));
        let w = (width(m, theme, &label, &chip.title).ceil() + chip.padding * 2.0) * d;
        ui.button_as(id("filter").child(i), [cx, p.filter[1], cx + w, p.filter[3]], None, &label, "chip", Flags { selected: *f == v.filter, ..Flags::default() });
        cx += w + gap;
    }
    let seg = ui.size("segmented");
    let item = theme.ui_style("segmented_item", &[]);
    let cell = SORTS.iter().map(|(_, n)| width(m, theme, n, &item.title)).fold(0.0, f32::max) + item.padding * 2.0;
    let sw = (cell * d + icon_w) * SORTS.len() as f32 + seg[1];
    let sy = (p.filter[1] + p.filter[3] - seg[1]) / 2.0;
    ui.segmented_icons(id("sort"), [p.filter[2] - sw, sy, p.filter[2], sy + seg[1]], &SORTS.map(|(_, n)| n), &[Some(Icon::Reset), Some(Icon::History)], v.sort);

    // 网格：滚动区里只画屏上那几行；每张卡都可点击编辑、右键管理。
    let mut right_card = None;
    let right_hit = v.input.context.then_some(v.pointer).flatten().filter(|&q| contains(p.grid, q));
    if v.cards.is_empty() {
        let mut out = Vec::new();
        let hint = if v.deck.total == 0 { "这个卡包还没有闪卡，点右上角「新建闪卡」或「从笔记选卡」加入" } else { "当前筛选下没有闪卡" };
        let cy = (p.grid[1] + p.grid[3]) / 2.0 - side.minor.line(d);
        text(&mut out, theme, [p.head[0], cy], p.head[2] - p.head[0], hint, &side.minor, d, Align::Center);
        ui.prims(out);
    } else {
        ui.scroll(id("grid").child(v.deck.key.map_or(0, |k| k.seed() as usize)), p.grid, p.grid_content(v.cards.len()), |ui, top| {
            let mut out = Vec::new();
            for i in p.cards_in(top, v.cards.len()) {
                let r = p.card(i, top);
                let hot = ui.hit(id("grid_card").child(i), r, "recall_card", Flags::default(), Cursor::Arrow);
                if right_hit.is_some_and(|q| contains(r, q)) {
                    right_card = Some((r, i));
                }
                card(&mut out, theme, m, v.deck, &v.cards[i], r, &hot, v.now, d);
            }
            ui.prims(out);
        });
    }
    Drawn { more, right_sub, right_card }
}

/// 一张卡：顶上一截卡包色页签；问题居中（短问题大字，长的小一号）；左下状态点 + 下次同一行。
#[allow(clippy::too_many_arguments)]
fn card(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, deck: &Deck, c: &Card, r: Rect, hot: &kb_theme::NodeStyle, now: i64, d: f32) {
    let s = paint::lifted(paint::style(theme, &["recall_card"], Some(&deck.color)), hot);
    let r = paint::raised(r, &s, d);
    sheet(out, r, &s, d);
    let pad = s.padding * d;
    let tab = paint::style(theme, &["recall_card_tab"], Some(&deck.color));
    let [tw, th] = tab.size.map(|v| v * d);
    let tx = r[0] + tab.padding * d;
    out.push(Prim::Fill { rect: [tx, r[1], tx + tw, r[1] + th], radius: tab.radius * d, corner: 1.0, color: tab.fill.0 });
    // 底下一行：状态点 + 下次。
    let row_h = s.minor.line(d);
    let row_y = r[3] - pad - row_h;
    let dot_size = theme.ui_style("recall_dot", &[]).size[0] * d;
    dot(out, theme, &deck.color, c, [r[0] + pad + dot_size, row_y + (row_h - dot_size) / 2.0], now, s.fill.0, d);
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
