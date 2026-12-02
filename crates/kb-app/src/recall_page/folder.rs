//! 一包画成文件夹（ui-redesign.md「闪卡规矩」文件夹，主人 2026-11-26 选定）：后片卡包色带页签，夹口露出一两张白纸，
//! 前片上半是封面，下半名字（右边写还要学几张）+ 记住比例条。只画，不管点击（点击在 mod.rs）。
//! 层次靠三样分开：后片是浅一档的卡包色，每张白纸带一道很淡的软影，前片上叠一道往上晕的软影（封面和后片同是浅色，靠它分前后；没有渐变、不描边）。

use std::sync::Arc;

use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;

use crate::{paint::{self, sheet, text}};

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

pub fn draw(out: &mut Vec<Prim>, theme: &Theme, deck: &Deck, r: Rect, lift: f32, drop_target: bool, d: f32) {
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
    // 前片：面 + 封面（顶上两角跟着前片圆，裁在前片里）。它也是叠在白纸上面的一层，先给同一道往上晕的软影。
    let fr_r = fr.radius * d;
    let lip = theme.ui_style("recall_lip", &[]).shadow;
    kb_scene::sheet::under(out, fr_rect, fr_r, &lip, d, lip.color.0);
    sheet(out, fr_rect, &fr, d);
    // 封面外扩半个像素、下沿落在整像素上：和前片的白底各自抗锯齿会在边上透出一条白线。
    let cover = [fr_rect[0] - 0.5, fr_rect[1] - 0.5, fr_rect[2] + 0.5, (fr_rect[1] + fr.band * d).round()];
    let fr_corner = kb_scene::sheet::corner(fr.corner, fr_r, fr_rect, 0.0);
    cover_art(out, theme, c, deck.cover.as_deref(), cover, [fr_r, fr_corner], d);
    // 拖拽闪卡悬停在此卡包上时：给前片外沿画一圈柔和的高亮提示框（走 Pen::border）。
    if drop_target {
        let accent = paint::style(theme, &["recall_meter"], Some(c)).fill;
        let drop = theme.ui_style("recall_drop", &[]);
        let pad = drop.padding * d;
        let ring = [fr_rect[0] - pad, fr_rect[1] - pad, fr_rect[2] + pad, fr_rect[3] + pad];
        let pen = kb_scene::pencil::Pen { pencil: &theme.pencil, color: accent.0, width: drop.band * d, dpr: d, seed: 0 };
        pen.border(out, ring, fr_r + pad, d, false, [0.0, 0.0]);
    }
    // 名字、记住比例条。
    let pad = fr.padding * d;
    let (x0, x1) = (fr_rect[0] + pad, fr_rect[2] - pad);
    let name_y = cover[3] + pad * 0.75;
    // 还要学的张数写在名字右边（0 张不写）；名字让出这一栏（数字靠这一栏左边起写）。
    let due = theme.ui_style("recall_due", &[]);
    let ready = deck.ready();
    let room = if ready > 0 { due.size[0] * d } else { 0.0 };
    text(out, theme, [x0, name_y], x1 - x0 - room, &deck.title, &f.title, d, Align::Start);
    if ready > 0 {
        text(out, theme, [x1 - room, name_y + (f.title.line(d) - due.title.line(d)) / 2.0], room, &ready.to_string(), &due.title, d, Align::Start);
    }
    let meter = paint::style(theme, &["recall_meter"], Some(c));
    let [mw, mh] = meter.size.map(|v| v * d);
    let my = name_y + f.title.line(d) + pad / 2.0;
    let bar = [x0, my, x0 + mw, my + mh];
    let share = if deck.total == 0 { 0.0 } else { deck.remembered as f32 / deck.total as f32 };
    out.push(Prim::Fill { rect: bar, radius: meter.radius * d, corner: 1.0, color: meter.fill2.0 });
    if share > 0.0 {
        out.push(Prim::Fill { rect: [bar[0], bar[1], bar[0] + mw * share, bar[3]], radius: meter.radius * d, corner: 1.0, color: meter.fill.0 });
    }
}

/// 封面：有自定义封面图片时铺满裁剪；没有则是一张平的浅色纸 + 居中闪卡线图。
fn cover_art(out: &mut Vec<Prim>, theme: &Theme, color: &str, cover_src: Option<&str>, r: Rect, [radius, corner]: [f32; 2], d: f32) {
    let s = paint::style(theme, &["recall_cover"], Some(color));
    let [cx, cy] = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
    out.push(Prim::Clip { rect: [r[0], r[1], r[2], r[3] + radius], radius, corner });
    out.push(Prim::Fill { rect: r, radius: 0.0, corner: 1.0, color: s.fill.0 });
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
