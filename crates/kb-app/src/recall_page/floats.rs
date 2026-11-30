//! 首页右栏：当前那一包（悬停的，没悬停就是到期最多的）的名字和数，下面它的卡散开浮着、各歪一点。
//! 格子两列三行，每格一张：位置在格子里错开、歪的角度都按卡键算（同一张卡每次画在同一处，不随帧跳）。

use kb_domain::{Id, recall::State};
use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;

use crate::{measure::Measure, paint::{self, sheet, text, width}};

use super::{
    data::{Card, Deck},
};

/// 两列三行：最多浮几张就是格子数。
const COLS: usize = 2;
const ROWS: usize = 3;

/// 右栏头行和每张预览卡的屏幕矩形（供点击进卡包、点卡编辑或拖拽到左侧卡包）。
pub struct Spots {
    pub head: Rect,
    pub cards: Vec<(Rect, Id)>,
}

/// 算右栏每张预览卡的位置和歪角（画和点击 / 拖拽命中共用这一份）。
/// `extra_top`：未分类视图顶部时间筛选栏占用的高度（物理像素）。
pub fn layout(theme: &Theme, deck: &Deck, cards: &[Card], side: Rect, extra_top: f32, d: f32) -> (Spots, Vec<(Rect, [f32; 2], f32)>) {
    let s = theme.ui_style("recall_side", &[]);
    let band = s.band * d;
    let head = [side[0], side[1], side[2], side[1] + band];
    let f = paint::style(theme, &["recall_float"], Some(&deck.color));
    let top = side[1] + band + extra_top;
    let (gw, gh) = ((side[2] - side[0]) / COLS as f32, ((side[3] - top) / ROWS as f32).max(0.0));
    let w = (f.size[0] * d).min(gw * (1.0 - f.lift));
    let h = w * f.size[1] / f.size[0];
    let mut hits = Vec::new();
    let mut rects = Vec::new();
    for (i, c) in cards.iter().take(COLS * ROWS).enumerate() {
        let (col, row) = ((i % COLS) as f32, (i / COLS) as f32);
        let [jx, jy, ja] = jitter(c);
        let room = [(gw - w).max(0.0), (gh - h).max(0.0)];
        let cx = side[0] + col * gw + gw / 2.0 + jx * room[0] / 2.0;
        let cy = top + row * gh + gh / 2.0 + jy * room[1] / 2.0;
        let r = [cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0];
        hits.push((r, c.node));
        rects.push((r, [cx, cy], (ja * f.band).to_radians()));
    }
    (Spots { head, cards: hits }, rects)
}

/// 画右栏顶部标题行（卡包色块 + 名称 + 一行小字：卡包是待学 / 总张数，「未分类」是拖放说明）。
pub fn draw_head(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, deck: &Deck, side: Rect, d: f32) {
    let s = theme.ui_style("recall_side", &[]);
    let key = paint::style(theme, &["recall_key"], Some(&deck.color));
    let band = s.band * d;
    let name_h = s.title.line(d);
    let y = side[1] + (band - name_h) / 2.0;
    let [kw, kh] = [key.size[0] * d * 2.0, key.size[1] * d * 2.0];
    out.push(Prim::Fill { rect: [side[0], y + name_h / 2.0 - kh / 2.0, side[0] + kw, y + name_h / 2.0 + kh / 2.0], radius: key.radius * d, corner: 1.0, color: key.fill.0 });
    let x = side[0] + kw * 2.0;
    text(out, theme, [x, y], side[2] - x, &deck.title, &s.title, d, Align::Start);
    let minor = if deck.key.is_none() {
        "可拖入左侧卡包".to_string()
    } else {
        format!("{} 张待学 · 共 {} 张", deck.ready(), deck.total)
    };
    let mx = x + width(m, theme, &deck.title, &s.title) * d + kw;
    text(out, theme, [mx, y + name_h - s.minor.line(d)], (side[2] - mx).max(0.0), &minor, &s.minor, d, Align::Start);
}

/// 画右栏的浮卡（仅输出卡片与空提示图元，供切换卡包时做"旧卡原地淡出 + 新卡右侧滑入"过渡动画）。
#[allow(clippy::too_many_arguments)]
pub fn draw_cards(out: &mut Vec<Prim>, theme: &Theme, deck: &Deck, cards: &[Card], side: Rect, extra_top: f32, dragging_node: Option<Id>, hot: &[kb_theme::NodeStyle], now: i64, d: f32) {
    let s = theme.ui_style("recall_side", &[]);
    let band = s.band * d;
    let f = paint::style(theme, &["recall_float"], Some(&deck.color));
    let (_, rects) = layout(theme, deck, cards, side, extra_top, d);
    if cards.is_empty() {
        let hint = if deck.key.is_none() {
            "当前时间范围内没有未分类闪卡，可点右上 ＋ 新建"
        } else {
            "这个卡包还没有闪卡，点左侧文件夹进入添加，或从右侧拖入"
        };
        text(out, theme, [side[0], side[1] + band + extra_top + 8.0 * d], side[2] - side[0], hint, &s.minor, d, Align::Start);
        return;
    }
    for (i, (c, (r, center, angle))) in cards.iter().take(COLS * ROWS).zip(rects).enumerate() {
        // 指着的那张浮起来一点（转角的中心跟着挪）。
        let f = hot.get(i).map_or_else(|| f.clone(), |h| paint::lifted(f.clone(), h));
        let up = hot.get(i).map_or(0.0, |h| h.lift * d);
        let (r, center) = ([r[0], r[1] - up, r[2], r[3] - up], [center[0], center[1] - up]);
        if dragging_node == Some(c.node) {
            let clip = [r[0] - 24.0 * d, r[1] - 24.0 * d, r[2] + 24.0 * d, r[3] + 24.0 * d];
            out.push(Prim::Layer { clip, alpha: 0.25, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] });
            draw_one(out, theme, &f, &deck.color, c, r, center, angle, now, d);
            out.push(Prim::Unlayer);
        } else {
            draw_one(out, theme, &f, &deck.color, c, r, center, angle, now, d);
        }
    }
}

/// 画单张浮卡（右栏普通态与拖拽幽灵卡共用）。
#[allow(clippy::too_many_arguments)]
pub fn draw_one(out: &mut Vec<Prim>, theme: &Theme, f: &kb_theme::NodeStyle, color: &str, c: &Card, r: Rect, center: [f32; 2], angle: f32, now: i64, d: f32) {
    let w = r[2] - r[0];
    let (title, fade) = theme.shown_title(&c.question);
    let title_style = kb_theme::TextStyle { opacity: f.title.opacity * fade, ..f.title };
    out.push(Prim::Turn { center, angle });
    sheet(out, r, f, d);
    let pad = f.padding * d;
    text(out, theme, [r[0] + pad, r[1] + pad], w - pad * 2.0, title, &title_style, d, Align::Start);
    text(out, theme, [r[0] + pad, r[3] - pad - f.minor.line(d)], w - pad * 2.0, state_word(c, now), &f.minor, d, Align::Start);
    dot(out, theme, color, c, [r[2] - pad, r[1] + pad], now, f.fill.0, d);
    out.push(Prim::Unturn);
}

/// 用 GPU 透明层对整组卡片做水平平移 `dx` 与整体透明度 `alpha` 过渡（无重影，无逐图元拷贝）。
pub fn push_layer(src: &[Prim], clip: Rect, dx: f32, alpha: f32, out: &mut Vec<Prim>) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.005 || src.is_empty() {
        return;
    }
    out.push(Prim::Layer { clip, alpha: a, transform: [1.0, 0.0, 0.0, 1.0, dx, 0.0] });
    out.extend(src.iter().cloned());
    out.push(Prim::Unlayer);
}

/// 状态的字：到期 / 新 / 学习中 / 记住了。
pub fn state_word(c: &Card, now: i64) -> &'static str {
    match c.state {
        _ if c.is_due(now) => "到期",
        State::New => "新",
        State::Learning => "学习中",
        State::Remembered => "记住了",
    }
}

/// 状态点（右上角，at 是点的右上）：新 = 空圈，学习中 = 半满，记住了 = 实心，到期 = 卡包色。
/// 圈是实心圆里再垫一个卡面色的小圆（不是描边：描边只走 Pen::border 那支铅笔，这里要的是干净的几何圈）；bg 是卡面色。
pub fn dot(out: &mut Vec<Prim>, theme: &Theme, color: &str, c: &Card, at: [f32; 2], now: i64, bg: [f32; 4], d: f32) {
    let s = paint::style(theme, &["recall_dot"], Some(color));
    let size = s.size[0] * d;
    let r = [at[0] - size, at[1], at[0], at[1] + size];
    let w = s.stroke.width * d;
    let inner = [r[0] + w, r[1] + w, r[2] - w, r[3] - w];
    let fill = |out: &mut Vec<Prim>, rect: Rect, color: [f32; 4]| out.push(Prim::Fill { rect, radius: size, corner: 1.0, color });
    match c.state {
        _ if c.is_due(now) => fill(out, r, s.fill2.0),
        State::Remembered => fill(out, r, s.fill.0),
        State::New | State::Learning => {
            fill(out, r, s.stroke.color.0);
            fill(out, inner, bg);
            if c.state == State::Learning {
                out.push(Prim::Clip { rect: [r[0], (r[1] + r[3]) / 2.0, r[2], r[3]], radius: 0.0, corner: 1.0 });
                fill(out, r, s.fill.0);
                out.push(Prim::Unclip);
            }
        }
    }
}

/// 按卡键算的三个 -1..1：横、竖的错开和歪的方向（FNV，稳定）。
fn jitter(c: &Card) -> [f32; 3] {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in c.node.to_string().bytes().chain(c.card.bytes()) {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    let unit = |k: u32| ((h >> k) & 0xffff) as f32 / 32767.5 - 1.0;
    [unit(0), unit(16), unit(32)]
}
