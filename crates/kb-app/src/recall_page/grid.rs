//! 卡包里：顶上返回钮 + 卡包名；一排状态片（全部 / 新 / 学习中 / 记住了 / 到期，各带数）+ 两档排序（到期先后 / 新建）；下面卡的网格，
//! 正面问题 + 状态点 + 下次。翻面、拖卡、多选还没做（restyle-v3.md P12b 行的落地记录）。

use kb_domain::recall::State;
use kb_scene::draw::{Align, Rect};
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Ui};

use crate::measure::Measure;

use super::{
    data::{Card, Deck},
    floats::{dot, state_word},
    id,
    look::{line, sheet, text, tinted, width},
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
    let back = ui.size("icon_button");
    let mid = (p.title[1] + p.title[3]) / 2.0;
    ui.icon_button(id("back"), [p.title[0], mid - back[1] / 2.0, p.title[0] + back[0], mid + back[1] / 2.0], Icon::ChevronLeft, Flags::default());
    let mut out = Vec::new();
    let x = p.title[0] + back[0] * 1.5;
    text(&mut out, theme, [x, mid - line(&page.title, d) / 2.0], p.title[2] - x, &v.deck.title, &page.title, d, Align::Start);
    ui.prims(out);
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
    let sw = SORTS.iter().map(|(_, n)| width(m, theme, n, &item.title) + item.padding * 2.0).sum::<f32>() * d + seg[1];
    let sy = (p.filter[1] + p.filter[3] - seg[1]) / 2.0;
    ui.segmented(id("sort"), [p.filter[2] - sw, sy, p.filter[2], sy + seg[1]], &SORTS.map(|(_, n)| n), v.sort);
    // 网格。
    let mut out = Vec::new();
    for (c, r) in v.cards.iter().zip(&p.cards) {
        card(&mut out, theme, v.deck, c, *r, v.now, d);
    }
    ui.prims(out);
}

fn card(out: &mut Vec<kb_scene::draw::Prim>, theme: &Theme, deck: &Deck, c: &Card, r: Rect, now: i64, d: f32) {
    let s = tinted(theme, "recall_card", &deck.color);
    sheet(out, r, &s, d);
    let pad = s.padding * d;
    // 短问题大字（≤ 6 字），长的小一号。
    let t = if c.question.chars().count() <= 6 { &s.title } else { &s.body };
    text(out, theme, [r[0] + pad, r[1] + pad], r[2] - r[0] - pad * 3.0, &c.question, t, d, Align::Start);
    text(out, theme, [r[0] + pad, r[3] - pad - line(&s.minor, d)], r[2] - r[0] - pad * 2.0, &next(c, now), &s.minor, d, Align::Start);
    dot(out, theme, &deck.color, c, [r[2] - pad, r[1] + pad], now, s.fill.0, d);
}

/// 下次：到期 / 新 / n 天后。
fn next(c: &Card, now: i64) -> String {
    match c.due {
        Some(t) if t > now => format!("{} 天后", (t - now + 86_399) / 86_400),
        _ => state_word(c, now).to_string(),
    }
}
