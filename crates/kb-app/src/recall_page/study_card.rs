//! 复习卡的画法：后面露两张卡底，卡本身（卡包签、问题、图、答案区：问答的答案、选择的选项、作答的两栏、填空的框），
//! 翻面（vello 是二维的：整块绕卡中心横向缩放近似转身，转到侧面时换脸）、撕纸那种的封纸，拖卡时的转角和卡顶的字。
//! 摆放来自 study_place.rs（卡没动时的位置），动起来是整块套一层 `Prim::Layer` 变换和 `Prim::Turn`，不改摆放。

use std::sync::Arc;

use kb_scene::draw::{Align, Paint, Prim, Rect, Tile};
use kb_theme::{NodeStyle, TextStyle, Theme};
use kb_ui::Ui;

use super::{
    study::{GRADES, Item, Reveal},
    study_data::{Kind, Rich},
    study_place::Places,
};
use crate::{measure::Measure, paint};

/// 这一帧这张卡的状态（study.rs 算好）。
pub struct View<'a> {
    pub item: &'a Item,
    /// 卡包色名（None = 部件本来的样子）、卡包名（左上的签）。
    pub color: Option<&'a str>,
    pub tag: &'a str,
    pub reveal: Reveal,
    /// 翻面、撕纸的进度（kb-motion 推的 0–1）。
    pub flip: f32,
    pub tear: f32,
    /// 位移、缩放（飞进堆）、绕底边中点的转角（弧度，拖卡）。
    pub off: [f32; 2],
    pub scale: f32,
    pub tilt: f32,
    /// 拖着时卡顶浮出的那一档（GRADES 的下标）。
    pub hint: Option<usize>,
    /// 画后面露出的两张卡底（飞走时不画：那叠留在原处，下一张从里面升起）。
    pub under: bool,
    /// 能点的选项过渡后的样子（按选项的次序；不能点时空着）。
    pub hot: &'a [NodeStyle],
}

fn style(theme: &Theme, part: &str, color: Option<&str>) -> NodeStyle {
    match color {
        Some(c) => paint::style(theme, &[part], Some(c)),
        None => theme.ui_style(part, &[]),
    }
}

/// 画卡；返回这一帧要摆输入框的矩形（作答一个、填空每空一个；揭开后没有）。
pub fn draw(ui: &mut Ui, theme: &Theme, m: &mut Measure, p: &Places, v: &View, d: f32) -> Vec<Rect> {
    let r = &theme.recall.study;
    let (card, under) = (style(theme, "study_card", v.color), theme.ui_style("study_under", &[]));
    let c = p.card;
    let mut out = Vec::new();
    if v.under {
        for k in [2.0, 1.0] {
            let (dy, dx) = (r.peek[0] * d * k, r.peek[1] * d * k);
            paint::sheet(&mut out, [c[0] + dx, c[1] + dy, c[2] - dx, c[3] + dy], &under, d);
        }
    }
    let Some(face) = &v.item.face else {
        paint::sheet(&mut out, c, &card, d);
        ui.prims(out);
        return Vec::new();
    };
    // 翻面只给自评那一路的脸（问答、作答、填空）；选择题判完只换颜色。
    let flips = v.reveal == Reveal::Flip && face.kind != Kind::Choice;
    let phi = if flips { v.flip * std::f32::consts::PI } else { 0.0 };
    let sx = phi.cos().abs().max(0.02) * v.scale;
    let back = !flips && v.item.shown || flips && v.flip >= 0.5;
    let center = [(c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0];
    let screen = [-1e5, -1e5, 1e5, 1e5];
    out.push(Prim::Layer { clip: screen, alpha: 1.0, transform: [sx, 0.0, 0.0, v.scale, center[0] - sx * center[0] + v.off[0], center[1] - v.scale * center[1] + v.off[1]] });
    out.push(Prim::Turn { center: [center[0], c[3]], angle: v.tilt });
    paint::sheet(&mut out, c, &card, d);
    // 左上卡包签：一小段卡包色条 + 名字。
    let t = &card.minor;
    let bh = t.line(d) * 0.45;
    let mid = (p.tag[1] + p.tag[3]) / 2.0;
    out.push(Prim::Fill { rect: [p.tag[0], mid - bh / 2.0, p.tag[0] + card.band * d, mid + bh / 2.0], radius: bh / 2.0, corner: 1.0, color: card.fill2.0 });
    paint::text(&mut out, theme, [p.tag[0] + card.band * d + bh * 2.0, p.tag[1]], p.tag[2] - p.tag[0], v.tag, t, d, Align::Start);
    let mut fields = Vec::new();
    // 翻面前的问答只有问题、占满整张卡，右下一道小折角。
    let whole = face.kind == Kind::Qa && flips && !back;
    if whole {
        let area = [p.ask[0], p.tag[3], p.ask[2], p.answer[3]];
        question(&mut out, theme, m, &face.question, area, &card, r.short, d);
        fold(&mut out, c, &under, r.fold * d);
    } else {
        // 上问下答，中间一道细线。填空揭开后问题区换成整句（答案描卡包色线）。
        let ask = if face.kind == Kind::Cloze && back { &face.answer } else { &face.question };
        question(&mut out, theme, m, ask, p.ask, &card, r.short, d);
        let y = p.answer[1] - card.padding * d / 4.0;
        out.push(Prim::Fill { rect: [c[0], y, c[2], y + under.stroke.width * d], radius: 0.0, corner: 1.0, color: under.stroke.color.0 });
        let a = theme.ui_style("study_answer", &[]);
        match face.kind {
            Kind::Qa => {
                if back || v.reveal == Reveal::Tear {
                    answer(&mut out, theme, &face.answer, p.answer, &a.title, d);
                }
            }
            Kind::Choice => {
                let marks = choices(&mut out, theme, p, face.options.as_slice(), v, d);
                // 钩 / 叉用 kb-ui 的图标（同评分钮）：先把前面的图元交出去，图标接着画在同一层变换里。
                ui.prims(std::mem::take(&mut out));
                for (r, icon) in marks {
                    ui.icon(r, icon, "study_option");
                }
                if v.item.shown {
                    let below = p.options.last().map_or(p.answer[1], |o| o[3] + card.padding * d / 2.0);
                    answer(&mut out, theme, &face.answer, [p.answer[0], below, p.answer[2], p.answer[3]], &a.title, d);
                }
            }
            Kind::Write => {
                if back {
                    columns(&mut out, theme, &v.item.typed, &face.answer, p.answer, &a, &under, d);
                } else {
                    let f = theme.ui_style("study_field", &[]);
                    paint::sheet(&mut out, p.field, &f, d);
                    fields.push(p.field);
                    if v.reveal == Reveal::Tear {
                        answer(&mut out, theme, &face.answer, [p.answer[0], p.field[3] + card.padding * d / 2.0, p.answer[2], p.answer[3]], &a.title, d);
                    }
                }
            }
            Kind::Cloze => fields = blanks(&mut out, theme, m, p, &face.blanks, v, back, d),
        }
        // 撕纸那种：答案区（作答在框下面）盖一张封纸，撕开时落下、转开、淡掉。
        let sealed = v.reveal == Reveal::Tear && matches!(face.kind, Kind::Qa | Kind::Write) && v.tear < 1.0;
        if sealed {
            let top = if face.kind == Kind::Write { p.field[3] + card.padding * d / 4.0 } else { y + under.stroke.width * d };
            seal(&mut out, theme, [c[0], top, c[2], c[3]], card.radius * d, v.tear, d);
        }
    }
    // 拖着：卡顶浮出被拖向的那一档。
    if let Some(g) = v.hint {
        let h = theme.ui_style("study_hint", &[]);
        paint::text(&mut out, theme, [c[0], c[1] + card.padding * d / 4.0], c[2] - c[0], GRADES[g].2, &h.title, d, Align::Center);
    }
    out.push(Prim::Unturn);
    out.push(Prim::Unlayer);
    ui.prims(out);
    fields
}

/// 问题：有图时左图右字（图圆角出血），短问题大字；在区域里竖着居中。
fn question(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, q: &Rich, area: Rect, card: &NodeStyle, short: f32, d: f32) {
    let mut area = area;
    let img = q.images.first();
    if let Some(src) = img {
        // 图占区域宽 img_w、3:2，竖着居中贴左边；字在它右边。
        let w = (area[2] - area[0]) * theme.recall.study.img_w;
        let h = (w * 2.0 / 3.0).min(area[3] - area[1]);
        let y = (area[1] + area[3] - h) / 2.0;
        image(out, [area[0], y, area[0] + w, y + h], src, card.radius * d * theme.recall.study.img_radius, theme);
        area[0] += w + card.padding * d / 2.0;
    }
    let t = if q.text.chars().count() as f32 <= short { &card.title } else { &card.body };
    let h = height(m, theme, &q.text, t, area[2] - area[0], d);
    let align = if img.is_some() { Align::Start } else { Align::Center };
    paint::text(out, theme, [area[0], (area[1] + area[3] - h) / 2.0], area[2] - area[0], &q.text, t, d, align);
}

/// 答案区的字和图（图在字上面，3:2）。
fn answer(out: &mut Vec<Prim>, theme: &Theme, a: &Rich, area: Rect, t: &TextStyle, d: f32) {
    let mut y = area[1];
    if let Some(src) = a.images.first() {
        let w = (area[2] - area[0]) * theme.recall.study.img_w;
        let h = (w * 2.0 / 3.0).min((area[3] - y) * 0.6);
        image(out, [area[0], y, area[0] + w, y + h], src, theme.ui_style("study_option", &[]).radius * d, theme);
        y += h + t.line(d) / 2.0;
    }
    paint::text(out, theme, [area[0], y], area[2] - area[0], &a.text, t, d, Align::Start);
}

/// 一张图：先铺内嵌底（解好之前、文件不在时露它），再在圆角里铺图。
fn image(out: &mut Vec<Prim>, r: Rect, src: &str, radius: f32, theme: &Theme) {
    let f = theme.ui_style("study_option", &[]).fill.0;
    out.push(Prim::Fill { rect: r, radius, corner: 1.0, color: f });
    out.push(Prim::Clip { rect: r, radius, corner: 1.0 });
    out.push(Prim::Image { rect: r, src: Arc::from(src), alpha: 1.0 });
    out.push(Prim::Unclip);
}

/// 选项：判前内嵌底（点了的多选是 _on 墨色那档）；判完选对的叶绿底 + 实心钩、对的没选淡叶绿 + 空心钩、选错的珊瑚底 + 叉，其余淡下去。
fn choices(out: &mut Vec<Prim>, theme: &Theme, p: &Places, options: &[(String, bool)], v: &View, d: f32) -> Vec<(Rect, kb_ui::Icon)> {
    let mut marks = Vec::new();
    for (i, ((text, right), r)) in options.iter().zip(&p.options).enumerate() {
        let on = v.item.picked.get(i).copied().unwrap_or(false);
        let (s, mark) = match (v.item.shown, on, *right) {
            (false, true, _) => (with_state(theme, "study_option", "on", v.color), None),
            (false, false, _) => (theme.ui_style("study_option", &[]), None),
            (true, true, true) => (with_state(theme, "study_option", "on", Some("green")), Some(kb_ui::Icon::Check)),
            (true, false, true) => (with_state(theme, "study_option", "missed", Some("green")), Some(kb_ui::Icon::Check)),
            (true, true, false) => (with_state(theme, "study_option", "on", Some("coral")), Some(kb_ui::Icon::Close)),
            (true, false, false) => (theme.ui_style("study_option", &["off"]), None),
        };
        let s = v.hot.get(i).map_or_else(|| s.clone(), |h| paint::lifted(s.clone(), h));
        let r = &paint::raised(*r, &s, d);
        paint::sheet(out, *r, &s, d);
        let pad = s.padding * d;
        let lh = s.title.line(d);
        let mut t = s.title.clone();
        t.opacity *= s.opacity;
        paint::text(out, theme, [r[0] + pad, (r[1] + r[3] - lh) / 2.0], r[2] - r[0] - 2.0 * pad - lh, text, &t, d, Align::Start);
        // 判完的钩 / 叉在行尾，一行字高。
        if let Some(icon) = mark {
            let at = [r[2] - pad - lh, (r[1] + r[3] - lh) / 2.0];
            marks.push(([at[0], at[1], at[0] + lh, at[1] + lh], icon));
        }
    }
    marks
}

/// 部件 + 它的一个状态，再按色板 color 合（判完的选项：叶绿、珊瑚）。
fn with_state(theme: &Theme, part: &str, state: &str, color: Option<&str>) -> NodeStyle {
    let tint = kb_theme::NodePatch { tint: color.map(str::to_string), ..kb_theme::NodePatch::default() };
    let own = format!("{part}_{state}");
    theme.resolve([theme.ui.parts.get(part), theme.ui.parts.get(&own), Some(&tint)].into_iter().flatten())
}

/// 作答揭开后：左右两栏"你写的 / 答案"，中间一道细线。
fn columns(out: &mut Vec<Prim>, theme: &Theme, mine: &str, a: &Rich, area: Rect, s: &NodeStyle, line: &NodeStyle, d: f32) {
    let gap = theme.ui_style("study_card", &[]).padding * d / 2.0;
    let mid = (area[0] + area[2]) / 2.0;
    out.push(Prim::Fill { rect: [mid, area[1], mid + line.stroke.width * d, area[3]], radius: 0.0, corner: 1.0, color: line.stroke.color.0 });
    let head = s.minor.line(d) * 1.6;
    for (x0, x1, name, body) in [(area[0], mid - gap, "你写的", Rich { text: mine.to_string(), images: Vec::new() }), (mid + gap, area[2], "答案", a.clone())] {
        paint::text(out, theme, [x0, area[1]], x1 - x0, name, &s.minor, d, Align::Start);
        answer(out, theme, &body, [x0, area[1] + head, x1, area[3]], &s.title, d);
    }
}

/// 填空的框：判前每空一个输入框（宽按答案字数）；判完对的叶绿底线，错的珊瑚底线 + 划掉你写的、后面是答案。
fn blanks(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, p: &Places, answers: &[String], v: &View, back: bool, d: f32) -> Vec<Rect> {
    let r = &theme.recall.study;
    let f = style(theme, "study_field", v.color);
    let mut fields = Vec::new();
    for (k, (ans, row)) in answers.iter().zip(&p.blanks).enumerate() {
        let em = f.title.size * d;
        let w = (ans.chars().count() as f32 * r.blank_em[0] * em + r.blank_em[1] * em + 2.0 * f.padding * d).min(row[2] - row[0]);
        let rect = [row[0], row[1], row[0] + w, row[3]];
        let mine = v.item.blanks.get(k).map_or("", String::as_str);
        if !back {
            paint::sheet(out, rect, &f, d);
            let lw = f.band * d;
            out.push(Prim::Fill { rect: [rect[0], rect[3] - lw, rect[2], rect[3]], radius: 0.0, corner: 1.0, color: f.accent.0 });
            fields.push(rect);
            continue;
        }
        // 判完：一行字 + 底线；错的先写划掉的你写的（小一点、淡），再写答案。
        let ok = super::study::same_answer(ans, mine);
        let s = with_state(theme, "study_field", "judged", Some(if ok { "green" } else { "coral" }));
        let pad = s.padding * d;
        let lh = s.title.line(d);
        let y = (row[1] + row[3] - lh) / 2.0;
        let mut x = row[0] + pad;
        if !ok && !mine.trim().is_empty() {
            let mut t = theme.ui_style("study_answer", &[]).minor;
            t.size = s.title.size * 0.85;
            let mw = paint::width(m, theme, mine, &t) * d;
            paint::text(out, theme, [x, y], mw + 1.0, mine, &t, d, Align::Start);
            let sy = y + lh / 2.0;
            out.push(Prim::Fill { rect: [x, sy, x + mw, sy + s.band * d / 2.0], radius: 0.0, corner: 1.0, color: t.color.0 });
            x += mw + pad;
        }
        let aw = paint::width(m, theme, ans, &s.title) * d;
        paint::text(out, theme, [x, y], row[2] - x, ans, &s.title, d, Align::Start);
        out.push(Prim::Fill { rect: [x, row[3] - s.band * d, x + aw, row[3]], radius: 0.0, corner: 1.0, color: s.accent.0 });
    }
    fields
}

/// 翻面前右下的小折角：一个三角，背面色。
fn fold(out: &mut Vec<Prim>, c: Rect, under: &NodeStyle, f: f32) {
    let (x, y) = (c[2], c[3]);
    out.push(Prim::Area { rings: vec![vec![[x - f, y], [x, y - f], [x - f, y - f]]], paint: Paint::Solid(under.fill2.0) });
}

/// 封纸：封纸色 + 纸纹，上沿一排齿孔（桌面色的小圆）；t = 撕开的进度：往下落、绕左上转开、淡掉。
fn seal(out: &mut Vec<Prim>, theme: &Theme, r: Rect, radius: f32, t: f32, d: f32) {
    let s = &theme.recall.seal;
    let desk = theme.ui_style("recall", &[]).fill.0;
    let dy = s.fall * d * t;
    out.push(Prim::Layer { clip: [-1e5, -1e5, 1e5, 1e5], alpha: 1.0 - t, transform: [1.0, 0.0, 0.0, 1.0, 0.0, dy] });
    out.push(Prim::Turn { center: [r[0], r[1]], angle: (s.turn * t).to_radians() });
    // 下沿跟卡一样圆，上沿是撕口（直的）。
    out.push(Prim::Clip { rect: [r[0], r[1] - radius, r[2], r[3]], radius, corner: 1.0 });
    out.push(Prim::Fill { rect: r, radius: 0.0, corner: 1.0, color: s.color.0 });
    out.push(Prim::Area { rings: vec![vec![[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]]], paint: Paint::Tile { tile: Tile::Paper, color: [0.0, 0.0, 0.0, s.grain], anchor: [r[0], r[1]], scale: s.grain_scale * d } });
    let (gap, hole) = (s.hole_gap * d, s.hole * d);
    let n = ((r[2] - r[0]) / gap).floor() as usize;
    let x0 = r[0] + ((r[2] - r[0]) - (n.saturating_sub(1)) as f32 * gap) / 2.0;
    for i in 0..n {
        let (cx, cy) = (x0 + i as f32 * gap, r[1] + s.hole_top * d);
        out.push(Prim::Fill { rect: [cx - hole / 2.0, cy - hole / 2.0, cx + hole / 2.0, cy + hole / 2.0], radius: hole / 2.0, corner: 1.0, color: desk });
    }
    out.push(Prim::Unclip);
    out.push(Prim::Unturn);
    out.push(Prim::Unlayer);
}

/// 一段字排在宽 w 里大约多高（按量出的宽折行；硬换行各算一行），竖着居中用。
fn height(m: &mut Measure, theme: &Theme, text: &str, t: &TextStyle, w: f32, d: f32) -> f32 {
    let lines: f32 = text.lines().map(|l| ((paint::width(m, theme, l, t) * d / w.max(1.0)).ceil()).max(1.0)).sum();
    let max = if t.max_lines > 0.0 { t.max_lines as f32 } else { f32::MAX };
    lines.clamp(1.0, max) * t.line(d)
}
