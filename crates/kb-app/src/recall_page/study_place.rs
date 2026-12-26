//! 复习页的摆放：唯一的函数 `places`，输入整窗、主题、这张卡要几块（选项、空），输出每一块的矩形（物理像素）。
//! 数全在主题 `[recall.study]` 和部件尺寸里；主人改布局只改这里（ui-layout-may-change：每页一个摆放函数）。
//! 卡上的东西都按"卡没动时"的位置摆；拖、飞、翻面是画的时候整块套变换，不改这里。

use kb_scene::draw::Rect;
use kb_theme::Theme;

use super::study_data::Kind;

/// 这张卡长什么样（摆放只要知道这些）。
pub struct Shape {
    pub kind: Kind,
    /// 问题里有图：问题区左图右字。
    pub image: bool,
    pub options: usize,
    pub explanation: bool,
    pub blanks: usize,
    /// 揭开后「相关」一行占的高（物理像素，0 = 没有这一行，答案区不让位）。
    pub related: f32,
}

pub struct Places {
    /// 左上返回钮、路径的起点（返回钮右边、竖着居中）、右上进度点那一条。
    pub back: Rect,
    pub path: [f32; 2],
    pub progress: Rect,
    pub card: Rect,
    /// 揭开后的上问下答：问题区、答案区（都在卡里、去掉了内边距）；问题里的图由画的那边按 img_w 摆在问题区左边。
    pub ask: Rect,
    pub answer: Rect,
    /// 卡左上的卡包签（色条 + 名字那一行）。
    pub tag: Rect,
    /// 卡右上「在白板上看」钮、卡内底部「相关」一行（没有这一行是零矩形）。
    pub locate: Rect,
    pub note: Rect,
    pub source: Rect,
    pub related: Rect,
    pub prev: Rect,
    pub next: Rect,
    pub grades: [Rect; 3],
    /// 右下已做堆。
    pub pile: Rect,
    /// 选择题的选项（答案区里一行一个）、多选的"确定"。
    pub options: Vec<Rect>,
    pub ok: Rect,
    /// 作答框（答案区顶上）、填空框（答案区里一行一个，宽按答案字数由画的那边收窄）。
    pub field: Rect,
    pub blanks: Vec<Rect>,
    /// 结束页：三堆的底（堆往上长）、统计那一行、"完成"。
    pub ends: [Rect; 3],
    pub stats: Rect,
    pub done: Rect,
}

pub fn places(theme: &Theme, win: [f32; 2], d: f32, s: &Shape) -> Places {
    let r = &theme.recall.study;
    let part = |p: &str| theme.ui_style(p, &[]);
    let (card, grade, round, ok) = (part("study_card"), part("study_grade"), part("round_button"), part("recall_start"));
    // 顶上一行：返回钮（同沉浸编辑页的外壳），右边进度点那一条和它竖着居中。
    let back = crate::page_shell::back(theme, d);
    let bar = theme.ui.page.bar.map(|v| v * d);
    let mid_y = (back[1] + back[3]) / 2.0;
    let path = [back[2] + theme.ui.page.bar_gap * d, mid_y];
    let dot = r.dot * d;
    let progress = [win[0] / 2.0, mid_y - dot / 2.0, win[0] - bar[0], mid_y + dot / 2.0];
    // 卡：宽固定（窗口窄了收窄），高按窗口在 [最矮, 最高] 里取，夹在顶和评分钮之间竖着居中。
    let [gw, gh] = grade.size.map(|v| v * d);
    let (top, bottom) = (r.top * d, win[1] - r.bottom * d - gh - r.grade_gap * d);
    let cw = (r.card_w * d).min(win[0] - 2.0 * (r.side * d + round.size[0] * d) - 2.0 * bar[0]);
    // 最矮卡高只是首选尺寸；小窗口必须先留出评分区、下边距和按钮的出场空间。
    let available = (win[1] - top - gh - r.grade_gap * d - bar[1].max(r.grade_gap * d)).max(0.0);
    let ch = (bottom - top).clamp(r.card_h[0] * d, r.card_h[1] * d).min(available);
    let cy = top + ((bottom - top - ch) / 2.0).max(0.0);
    let cx = (win[0] - cw) / 2.0;
    let card_r = [cx, cy, cx + cw, cy + ch];
    let pad = card.padding * d;
    let lower = if ch < r.card_h[0] * d { pad / 2.0 } else { pad };
    let inner = [card_r[0] + pad, card_r[1] + pad, card_r[2] - pad, card_r[3] - lower];
    let tag_h = card.minor.line(d);
    let [tw, th] = part("chat_tool_button").size.map(|v| v * d);
    let mid_tag = card_r[1] + pad / 2.0 + tag_h / 2.0;
    let locate = [inner[2] - tw, mid_tag - th / 2.0, inner[2], mid_tag + th / 2.0];
    let tool = part("chat_tool_button");
    // 两个汉字，保留两侧内边距和字宽取整余量。
    let label_w = (tool.title.size + tool.padding * 2.0) * 2.0 * d;
    let note = [locate[0] - label_w, locate[1], locate[0], locate[3]];
    let source = [note[0] - label_w, locate[1], note[0], locate[3]];
    let tag = [inner[0], card_r[1] + pad / 2.0, source[0] - pad / 2.0, card_r[1] + pad / 2.0 + tag_h];
    // 上问下答：问题区占卡高一个比例（选择题小一点，带图大一点），细线下面是答案区。
    let share = match (s.kind, s.image) {
        (_, true) => r.ask_img,
        (Kind::Choice, _) => r.ask_choice,
        _ => r.ask,
    };
    let split = card_r[1] + ch * share;
    let ask = [inner[0], tag[3], inner[2], split];
    // 「相关」一行贴着卡内底边，答案区让出它的高。
    let rel_h = s.related;
    let related = if rel_h > 0.0 { [inner[0], inner[3] - rel_h, inner[2], inner[3]] } else { [0.0; 4] };
    let answer = [inner[0], split + pad / 2.0, inner[2], if rel_h > 0.0 { related[1] - pad / 2.0 } else { inner[3] }];
    // 选项、空、作答框都在答案区里从上往下排。
    let og = r.option_gap * d;
    let row = |i: usize, h: f32| [answer[0], answer[1] + i as f32 * (h + og), answer[2], answer[1] + i as f32 * (h + og) + h];
    let fit = |n: usize, h: f32, tail: f32| (((answer[3] - answer[1] + og - tail) / n.max(1) as f32 - og).max(th)).min(h);
    // 从一开始就为解析留一行，揭开后选项位置保持稳定。
    let tail = if s.explanation { part("study_answer").title.line(d) + og } else { 0.0 };
    let oh = fit(s.options, r.option_h * d, tail);
    let options = (0..s.options).map(|i| row(i, oh)).collect();
    let fh = fit(s.blanks, r.field_h * d, 0.0);
    let blanks = (0..s.blanks).map(|i| row(i, fh)).collect();
    let field = row(0, fh);
    let [ow, oh2] = ok.size.map(|v| v * d);
    // 卡两边 ‹ ›，竖着居中。
    let [rw, rh] = round.size.map(|v| v * d);
    let side = r.side * d;
    let ry = (card_r[1] + card_r[3] - rh) / 2.0;
    let prev = [card_r[0] - side - rw, ry, card_r[0] - side, ry + rh];
    let next = [card_r[2] + side, ry, card_r[2] + side + rw, ry + rh];
    // 三颗评分钮：卡下面居中一排。
    let gg = grade.padding * d;
    let gy = card_r[3] + r.grade_gap * d;
    // 多选确认与评分互斥，共用下方操作区，不盖住最后一行选项。
    let ok_r = [(win[0] - ow) / 2.0, gy, (win[0] + ow) / 2.0, gy + oh2];
    let gx = (win[0] - 3.0 * gw - 2.0 * gg) / 2.0;
    let grades = [0, 1, 2].map(|i| [gx + i as f32 * (gw + gg), gy, gx + i as f32 * (gw + gg) + gw, gy + gh]);
    let [pw, ph] = r.pile.map(|v| v * d);
    let pg = r.pile_gap * d;
    let pile = [win[0] - pg - pw, win[1] - pg - ph, win[0] - pg, win[1] - pg];
    // 结束页：三堆一排居中（堆底对齐），下面统计一行、再下面"完成"；整块在窗口里竖着居中。
    let [ew, eh] = r.end_pile.map(|v| v * d);
    let eg = r.end_gap * d;
    let er = r.end_row * d;
    let block = eh + 3.0 * er + oh2;
    let ey = (win[1] - block) / 2.0;
    let ex = (win[0] - 3.0 * ew - 2.0 * eg) / 2.0;
    let ends = [0, 1, 2].map(|i| [ex + i as f32 * (ew + eg), ey, ex + i as f32 * (ew + eg) + ew, ey + eh]);
    let stats = [ex, ey + eh + 2.0 * er, ex + 3.0 * ew + 2.0 * eg, ey + eh + 3.0 * er];
    let dw = ow;
    let done = [(win[0] - dw) / 2.0, stats[3] + er, (win[0] + dw) / 2.0, stats[3] + er + oh2];
    Places { back, path, progress, card: card_r, ask, answer, tag, locate, note, source, related, prev, next, grades, pile, options, ok: ok_r, field, blanks, ends, stats, done }
}
