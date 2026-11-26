//! 视图组件（design/views.md）：一条查询 × 一种画法。这里是骨架：一张纸、标题一行、按 `show` 分派给画法。
//! 行由 kb-app 在后台出好（`BuildCx::feed`），这里只取、只画看得见的；还没出好时只有纸和标题。
//! 一种画法一个文件，加一种 = 新文件 + `DRAWINGS` 加一行（同组件注册表）。样子来自主题 `[component.view]`，
//! `[component.view_<画法>]` 盖在上面（默认大小、一行多高）。白板和以后的页面都走这里，只是 k 不同。

use kb_domain::{view::{self, Feed, Show, Span, View}, Id};
use kb_theme::{NodeStyle, Theme};

use crate::{
    components::{BuildCx, Component, Hit},
    draw::{Align, Prim, Rect},
    measure,
    painter::Painter,
    sheet,
};

mod bars;
mod board;
mod calendar;
mod card;
mod gallery;
mod list;
mod matrix;
mod month;
mod nav;
mod parts;
mod proposals;
pub mod table;
mod timeline;
mod todo;
mod tree;

pub use calendar::Slots;

pub struct ViewCard;

/// 画法拿到的：视图、行、纸里标题下面那块（屏幕像素）、样式。
pub struct Vx<'a> {
    pub view: &'a View,
    pub feed: &'a Feed,
    pub body: Rect,
    pub st: &'a NodeStyle,
    pub cx: &'a BuildCx<'a>,
}

/// 一种画法：按自己的版面画行，报点得到、放得下的地方。两者用同一份版面函数，画的和点的一致。
pub trait Drawing: Sync {
    fn show(&self) -> Show;
    fn build(&self, vx: &Vx, p: &mut Painter);
    fn hits(&self, vx: &Vx) -> Vec<(Rect, Hit)>;
    /// 同一种 `show` 有几种跨度（日历的周 / 日 / 月）时各占一行，写它管哪一种；不分跨度的是 None。
    fn span(&self) -> Option<Span> {
        None
    }
    /// 块名旁边的张数：默认是行数，待办只数没做完的。
    fn count(&self, feed: &Feed) -> usize {
        feed.rows.len()
    }
}

const DRAWINGS: &[&dyn Drawing] = &[&list::List, &table::Table, &board::Board, &calendar::Calendar(Span::Week), &calendar::Calendar(Span::Day), &month::Month, &timeline::Timeline, &gallery::Gallery, &matrix::Matrix, &tree::Tree, &todo::Todo, &proposals::Proposals, &bars::Bars];

/// 视图用哪个画法：`show` 对上，分跨度的再对 `span`（日历不写跨度就是周）。
fn drawing(v: &View) -> Option<&'static dyn Drawing> {
    DRAWINGS.iter().copied().find(|d| d.show() == v.show && d.span().is_none_or(|s| s == v.span.unwrap_or(Span::Week)))
}

/// 时间线和日历是同一套日程的样子（桌面上直接躺着、日期行、今天列），共用 `[component.view_calendar]`。
pub(crate) fn style(theme: &Theme, show: Show) -> NodeStyle {
    theme.component_style(view::KIND, if show == Show::Timeline { Show::Calendar } else { show }.key())
}

/// 标题一行（字号 × 行高）占的高；标题只许一行，版面才是确定的。
fn title_h(st: &NodeStyle, k: f32) -> f32 {
    st.title.size * st.title.line_height * k
}

/// 纸里标题下面那块：四边留 padding，标题和行之间再留半个。
pub(crate) fn body(r: Rect, st: &NodeStyle, k: f32) -> Rect {
    let pad = st.padding * k;
    [r[0] + pad, r[1] + pad + title_h(st, k) + pad / 2.0, r[2] - pad, r[3] - pad]
}

/// 行里的字在屏上小过中间档的门槛（主题 `[lod] middle`，同卡片：正文看不清了只剩标题）就只留纸和标题。
pub(crate) fn readable(st: &NodeStyle, cx: &BuildCx) -> bool {
    st.body.size * cx.k / cx.dpr >= cx.theme.lod.middle
}

pub fn painter<'a>(out: &'a mut Vec<Prim>, cx: &'a BuildCx, st: &NodeStyle) -> Painter<'a> {
    let r = cx.rect;
    let g = &cx.theme.global;
    let anchor = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
    Painter { out, k: cx.k, dpr: cx.dpr, corner_min: cx.theme.lod.corner * cx.dpr, pencil: &cx.theme.pencil, seed: cx.seed, opacity: st.opacity, anchor, font: &g.font, font_mono: &g.font_mono, doodles: &cx.theme.doodle, dry: false }
}

/// 一张纸加标题一行：视图和表格组件的外框，只有这一份。
pub(crate) fn paper(p: &mut Painter, st: &NodeStyle, r: Rect, k: f32, title: &str) {
    sheet::paint(p, r, st, st.fill);
    let pad = st.padding * k;
    p.text(title, &st.title, r[0] + pad, r[1] + pad, r[2] - r[0] - pad * 2.0, Align::Start, 1.0);
}

impl Component for ViewCard {
    fn kind(&self) -> &'static str {
        view::KIND
    }

    fn size(&self, data: &str, theme: &Theme) -> [f32; 2] {
        let show = serde_json::from_str::<View>(data).map_or(Show::List, |v| v.show);
        style(theme, show).size
    }

    fn build(&self, data: &str, cx: &BuildCx, out: &mut Vec<Prim>) {
        // 数据坏了就不画：命令层写进去的总是合法的，坏数据只可能来自手改的库。
        let Ok(v) = serde_json::from_str::<View>(data) else { return };
        let st = style(cx.theme, v.show);
        let (r, k) = (cx.rect, cx.k);
        let mut p = painter(out, cx, &st);
        paper(&mut p, &st, r, k, &v.title);
        let pad = st.padding * k;
        if readable(&st, cx)
            && let (Some(feed), Some(d)) = (cx.feed, drawing(&v))
        {
            // 块名后面的张数（tag 色小字，和标题同一条基线）。
            let x = r[0] + pad + measure::width(&v.title, st.title.size, st.title.tracking) * k + pad / 2.0;
            let dy = (st.title.size * st.title.line_height - st.tag.size * st.tag.line_height) * k / 2.0;
            p.text(&d.count(feed).to_string(), &st.tag, x, r[1] + pad + dy, (r[2] - x - pad).max(0.0), Align::Start, 1.0);
            d.build(&Vx { view: &v, feed, body: body(r, &st, k), st: &st, cx }, &mut p);
        }
    }

    fn hits(&self, data: &str, cx: &BuildCx) -> Vec<(Rect, Hit)> {
        let (Ok(v), Some(feed)) = (serde_json::from_str::<View>(data), cx.feed) else { return Vec::new() };
        let st = style(cx.theme, v.show);
        let mut out = Vec::new();
        // 整张纸收卡（查询里有能写回的条件时）；画法报的格子、行压在上面。
        if !feed.drop.is_empty() {
            out.push((cx.rect, Hit::Drop(feed.drop.clone())));
        }
        if let Some(d) = drawing(&v).filter(|_| readable(&st, cx)) {
            // 拖卡挂到别的卡下面（design/views.md「目标层级」）：目标树里每个节点、别的画法里长期和中期目标的卡都收；
            // 垫在那张卡的 `Card` 下面，点它照旧是聚焦。
            let owns = |id: Id| v.show == Show::Tree || feed.rows.iter().any(|r| r.id == id && r.level.as_ref().is_some_and(|l| l.horizon.owns()));
            for (r, h) in d.hits(&Vx { view: &v, feed, body: body(cx.rect, &st, cx.k), st: &st, cx }) {
                if let Hit::Card(id) = h
                    && owns(id)
                {
                    out.push((r, Hit::Parent(id)));
                }
                out.push((r, h));
            }
        }
        out
    }
}
