//! 一包画成文件夹（ui-redesign.md「闪卡规矩」文件夹，主人 2026-11-26 选定）：后片卡包色带页签，夹口露出几张卡（张数多露得多），
//! 前片上半是封面，下半名字 + 到期数 / 总数 + 记住比例条。只画，不管点击（点击在 mod.rs）。
//! 封面：卡包现在没有封面照片的数据（recall.md「卡包」只有名字、颜色、上一层），所以一律是卡包色渐变 + 线图。

use std::sync::Arc;

use kb_scene::draw::{Align, Paint, Prim, Rect};
use kb_theme::Theme;

use crate::{measure::Measure, paint::{self, sheet, text, width}};

use super::{
    data::Deck,
};

/// 前片的矩形（封面左上的小圆钮按它摆）。lift：悬停的程度 0–1（kb-motion 推过来的）。
pub fn front(theme: &Theme, r: Rect, lift: f32, d: f32) -> Rect {
    let (f, fr) = (theme.ui_style("recall_folder", &[]), theme.ui_style("recall_front", &[]));
    let up = f.lift * lift * d;
    let down = fr.lift * lift * d;
    [r[0], r[3] - fr.size[1] * d - up + down, r[2], r[3] - up + down]
}

pub fn draw(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, deck: &Deck, r: Rect, lift: f32, drop_target: bool, d: f32) {
    let c = deck.color.as_str();
    let (f, tab, peek, rule, fr) = (paint::style(theme, &["recall_folder"], Some(c)), paint::style(theme, &["recall_tab"], Some(c)), theme.ui_style("recall_peek", &[]), theme.ui_style("recall_peek_rule", &[]), theme.ui_style("recall_front", &[]));
    let up = f.lift * lift * d;
    let r = [r[0], r[1] - up, r[2], r[3] - up];
    // 后片：页签从后片上沿往上长，后片本身在页签下面。
    let th = tab.size[1] * d;
    let back = [r[0], r[1] + th, r[2], r[3]];
    let tab_rect = [r[0], r[1], r[0] + tab.size[0] * d, back[1] + tab.radius * d * 2.0];
    let tab_r = tab.radius * d;
    out.push(Prim::Fill { rect: tab_rect, radius: tab_r, corner: kb_scene::sheet::corner(tab.corner, tab_r, tab_rect, 0.0), color: tab.fill.0 });
    sheet(out, back, &f, d);
    // 夹口露出的卡：每 rule.band 张露一张，最多 rule.lift 张；越靠后的越往上、往里缩。悬停时一起往上抽。
    let fr_rect = front(theme, [r[0], r[1] + up, r[2], r[3] + up], lift, d);
    let shown = deck.total.div_ceil(rule.band.max(1.0) as usize).min(rule.lift as usize);
    let [inset, step] = peek.size.map(|v| v * d);
    let pull = peek.lift * lift * d;
    let note = theme.ui_style("recall_peek_line", &[]);
    let extra = note.band * d;
    for i in (0..shown).rev() {
        let k = (i + 1) as f32;
        let top = fr_rect[1] - step * k - extra - pull;
        let card = [r[0] + inset * k, top, r[2] - inset * k, fr_rect[1] + step * 4.0];
        sheet(out, card, &peek, d);
        // 最靠前的那张露得多一点，上面两道淡墨字条，像写过字。
        if i == 0 {
            let [bar, gap] = note.size.map(|v| v * d);
            let (x, w) = (card[0] + note.padding * d, card[2] - card[0] - note.padding * d * 2.0);
            for (n, share) in [note.scale, note.lift].into_iter().enumerate() {
                let y = card[1] + gap + n as f32 * (bar + gap);
                out.push(Prim::Fill { rect: [x, y, x + w * share, y + bar], radius: note.radius * d, corner: 1.0, color: note.fill.0 });
            }
        }
    }
    // 前片：面 + 封面（顶上两角跟着前片圆，裁在前片里）。
    sheet(out, fr_rect, &fr, d);
    let cover = [fr_rect[0], fr_rect[1], fr_rect[2], fr_rect[1] + fr.band * d];
    let fr_r = fr.radius * d;
    let fr_corner = kb_scene::sheet::corner(fr.corner, fr_r, fr_rect, 0.0);
    cover_art(out, theme, c, deck.cover.as_deref(), cover, [fr_r, fr_corner], d);
    // 拖拽闪卡悬停在此卡包上时：给前片外沿画一圈柔和的高亮提示框（走 Pen::border）。
    if drop_target {
        let accent = paint::style(theme, &["recall_meter"], Some(c)).fill;
        let pad = 2.0 * d;
        let ring = [fr_rect[0] - pad, fr_rect[1] - pad, fr_rect[2] + pad, fr_rect[3] + pad];
        let pen = kb_scene::pencil::Pen { pencil: &theme.pencil, color: accent.0, width: 2.2 * d, dpr: d, seed: 0 };
        pen.border(out, ring, fr_r + pad, d, false, [0.0, 0.0]);
    }
    // 名字、到期 / 总数、记住比例条。
    let pad = fr.padding * d;
    let (x0, x1) = (fr_rect[0] + pad, fr_rect[2] - pad);
    let name_y = cover[3] + pad * 0.75;
    text(out, theme, [x0, name_y], x1 - x0, &deck.title, &f.title, d, Align::Start);
    let num_y = name_y + f.title.line(d);
    let ready = deck.ready().to_string();
    text(out, theme, [x0, num_y], x1 - x0, &ready, &f.body, d, Align::Start);
    let ready_w = width(m, theme, &ready, &f.body) * d;
    let minor_y = num_y + f.body.line(d) - f.minor.line(d);
    text(out, theme, [x0 + ready_w + pad / 2.0, minor_y], x1 - x0, &format!("/ {}", deck.total), &f.minor, d, Align::Start);
    let meter = paint::style(theme, &["recall_meter"], Some(c));
    let [mw, mh] = meter.size.map(|v| v * d);
    let my = num_y + f.body.line(d) / 2.0 - mh / 2.0;
    let bar = [x1 - mw, my, x1, my + mh];
    let share = if deck.total == 0 { 0.0 } else { deck.remembered as f32 / deck.total as f32 };
    out.push(Prim::Fill { rect: bar, radius: meter.radius * d, corner: 1.0, color: meter.fill2.0 });
    if share > 0.0 {
        out.push(Prim::Fill { rect: [bar[0], bar[1], bar[0] + mw * share, bar[3]], radius: meter.radius * d, corner: 1.0, color: meter.fill.0 });
    }
}

/// 封面：有自定义封面图片时铺满裁剪；没有则画卡包色径向渐变 + 居中闪卡线图。
pub fn cover_art(out: &mut Vec<Prim>, theme: &Theme, color: &str, cover_src: Option<&str>, r: Rect, [radius, corner]: [f32; 2], d: f32) {
    let s = paint::style(theme, &["recall_cover"], Some(color));
    let [cx, cy] = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
    out.push(Prim::Clip { rect: [r[0], r[1], r[2], r[3] + radius], radius, corner });
    let ring = vec![[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]];
    let mid = s.fill.mix(s.fill2, 0.5).0;
    out.push(Prim::Area { rings: vec![ring], paint: Paint::Radial { center: [cx, cy], radius: (r[2] - r[0]) / 2.0, stops: [(0.0, s.fill.0), (0.6, mid), (1.0, s.fill2.0)] } });
    if let Some(src) = cover_src.filter(|s| !s.is_empty()) {
        out.push(Prim::Image { rect: r, src: Arc::from(src), alpha: 1.0 });
        out.push(Prim::Unclip);
        return;
    }
    out.push(Prim::Unclip);
    if let Some(doodle) = theme.doodle.get(kb_ui::Icon::Cards.doodle()) {
        let size = s.size[0] * d;
        let ink = kb_scene::doodle::Ink { ink: s.stroke.color.0, paper: s.stroke.color.0, tint: None, width: s.stroke.width * d };
        kb_scene::doodle::paint(out, doodle, [cx - size / 2.0, cy - size / 2.0], size, &ink);
    }
}
