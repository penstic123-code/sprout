//! 卡包里：顶上返回钮 + 卡包名；一排状态片（全部 / 新 / 学习中 / 记住了 / 到期，各带数）+ 两档排序（到期先后 / 新建）；下面卡的网格，
//! 正面问题 + 状态点 + 下次。翻面、拖卡、多选还没做（restyle-v3.md P12b 行的落地记录）。

use kb_domain::recall::State;
use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Ui};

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

/// 排序的两档（`deck_cards` 的 sort）：到期先后 / 新建在前。
pub const SORTS: [(&str, &str); 2] = [("due", "到期先后"), ("created", "新建")];

pub struct View<'a> {
    pub deck: &'a Deck,
    /// 已按排序和筛选挑好的卡。
    pub cards: &'a [Card],
    pub filter: Filter,
    pub sort: usize,
    pub now: i64,
}

pub fn draw(ui: &mut Ui, theme: &Theme, m: &mut Measure, v: &View, p: &Places, d: f32) {
    let page = theme.ui_style("recall", &[]);
    // 顶行：白圆返回钮（同 ＋ 钮）+ 卡包色小签 + 名字 + 张数；右边墨色"▶ 开始 n"（复习这一包，没到期就灰着）。
    let back = theme.ui_style("recall_plus", &[]).size.map(|v| v * d);
    let mid = (p.title[1] + p.title[3]) / 2.0;
    ui.icon_button_as(id("back"), [p.title[0], mid - back[1] / 2.0, p.title[0] + back[0], mid + back[1] / 2.0], Icon::ChevronLeft, "recall_plus", Flags::default());
    let gap = theme.ui_style("recall_filter", &[]).size[0] * d * 2.0;
    let key = paint::style(theme, &["recall_key"], Some(&v.deck.color));
    let [kw, kh] = [key.size[0] * d * 1.6, key.size[1] * d * 2.0];
    let kx = p.title[0] + back[0] + gap;
    let mut out = Vec::new();
    out.push(Prim::Fill { rect: [kx, mid - kh / 2.0, kx + kw, mid + kh / 2.0], radius: key.radius * d, corner: 1.0, color: key.fill.0 });
    let x = kx + kw + gap / 2.0;
    text(&mut out, theme, [x, mid - page.title.line(d) / 2.0], p.title[2] - x, &v.deck.title, &page.title, d, Align::Start);
    let side = theme.ui_style("recall_side", &[]);
    let nx = x + width(m, theme, &v.deck.title, &page.title) * d + gap / 2.0;
    text(&mut out, theme, [nx, mid + page.title.line(d) / 2.0 - side.minor.line(d)], p.title[2] - nx, &v.deck.total.to_string(), &side.minor, d, Align::Start);
    ui.prims(out);
    let flags = Flags { disabled: v.deck.due == 0, ..Flags::default() };
    ui.button_as(id("start"), p.deck_start, Some(Icon::Play), &format!("开始 {}", v.deck.due), "recall_start", flags);
    // 状态片一排，右边排序。
    let gap = theme.ui_style("recall_filter", &[]).size[0] * d;
    // 片按选中时（字重一点）的字量宽，切换时宽度不变、字不被挤掉；向上取整免得差一点就折行。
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
    // 每档带图标：到期先后 ↻、新建 ＋（图标占 icon 宽，加在每档的宽上）。
    // 各档等宽（kb-ui 分段），按最宽那档算。
    let cell = SORTS.iter().map(|(_, n)| width(m, theme, n, &item.title)).fold(0.0, f32::max) + item.padding * 2.0;
    let sw = (cell * d + ui.size("icon")[0]) * SORTS.len() as f32 + seg[1];
    let sy = (p.filter[1] + p.filter[3] - seg[1]) / 2.0;
    ui.segmented_icons(id("sort"), [p.filter[2] - sw, sy, p.filter[2], sy + seg[1]], &SORTS.map(|(_, n)| n), &[Some(Icon::Reset), Some(Icon::Plus)], v.sort);
    // 网格：滚动区里只画屏上那几行（两千张的包每帧也只量、只画一屏）。滚动量按卡包记，换包从顶上看起。
    ui.scroll(id("grid").child(v.deck.key.map_or(0, |k| k.seed() as usize)), p.grid, p.grid_content(v.cards.len()), |ui, top| {
        let mut out = Vec::new();
        for i in p.cards_in(top, v.cards.len()) {
            card(&mut out, theme, m, v.deck, &v.cards[i], p.card(i, top), v.now, d);
        }
        ui.prims(out);
    });
}

/// 一张卡：顶上一截卡包色页签；问题居中（短问题大字，长的小一号）；左下状态点 + 下次同一行。
#[allow(clippy::too_many_arguments)]
fn card(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, deck: &Deck, c: &Card, r: Rect, now: i64, d: f32) {
    let s = paint::style(theme, &["recall_card"], Some(&deck.color));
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
    let t = if c.question.chars().count() <= 6 { &s.title } else { &s.body };
    let avail = r[2] - r[0] - pad * 2.0;
    let lines = ((width(m, theme, &c.question, t) * d / avail).ceil() as usize).clamp(1, t.max_lines.max(1.0) as usize);
    let h = lines as f32 * t.line(d);
    let (top, bottom) = (r[1] + th, row_y);
    text(out, theme, [r[0] + pad, (top + bottom - h) / 2.0], avail, &c.question, t, d, Align::Center);
}

/// 下次：到期 / 新 / n 天后。
fn next(c: &Card, now: i64) -> String {
    match c.due {
        Some(t) if t > now => format!("{} 天后", (t - now + 86_399) / 86_400),
        _ => state_word(c, now).to_string(),
    }
}
