//! 远看收成一块的框（ui-redesign.md「远看规矩」细节档，restyle-v3.md 2.8；样子在主题 [frame.cover]）：
//! 框里的卡标题读不出了（walk.rs 逐框判），这个框画成一叠真纸（主人 2026-11-27：不要平的色块）——和近看的卡同一种纸、棱和影：
//! 底下错开露出几张，纸色是框里卡的卡面（看得出里面是什么），顶上一张盖住里面的卡，左上探出区域色页签。
//! 卡面就是框自己的矩形：同一个中心、同样大，缩放时不挪、不跟别的框换大小，只换样子（主人 2026-11-26：位置固定，只是外观变化）。
//! 顶上那张是纸：上部是封面（框里有照片铺第一张，没有铺区域淡底 + 居中图标），下面那截纸写名字和张数；
//! 名字只写"·"前那段，取放得进的最大字号（不设上限，大框大字），什么都不探出卡边；放不下读得出的字号（[lod] read）就不写字。
//! 页签、底下的纸、圆角是屏上像素；块窄到页签占不下左半边时一起按比例收（小块不挂比它还宽的色签、不变成一颗圆）。每叠二十来个图元，和框里有多少张卡无关。
//! 只画，不判断哪一档（board/cards.rs 定）；颜色全从主题取（令牌、区域色配方），深色桌面上纸仍是纸色。

use kb_theme::{Rgba, Theme, WellStyle};

use crate::{
    doodle,
    draw::{Prim, Rect},
    frame::{self, Pivot},
    measure, sheet,
};

/// 画一块：p.rect 是框在屏上的矩形（物理像素）；faces：框里卡的卡面色（前几种不同的，底下露出的纸按它上色，看得出里面是什么）。
pub fn stack(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme, faces: &[Rgba]) {
    let c = &p.look.cover;
    let (r, d, o) = (p.rect, p.dpr, p.opacity);
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    if w <= 0.0 || h <= 0.0 || o <= 0.0 {
        return;
    }
    let tint = p.tint.or(theme.global.tint.as_deref());
    let elev = theme.elev.get(&c.elev).cloned().unwrap_or_default();
    // 页签、底下的纸、圆角（屏上像素）：页签连左边距占不下块的左半边时一起按比例收（小块不变成一颗圆、不挂比它还宽的签）。
    let deco = d * (w / 2.0 / ((c.tab[0] + c.tab[1]) * d)).min(1.0);
    let radius = (c.radius * deco).min(w / 2.0).min(h / 2.0);
    let corner = sheet::corner(c.corner, radius, r, theme.lod.corner * d);
    // 从下往上：整叠的环境影 → 底下露出的纸（最下面的先画，各带一层贴着的影和纸的棱，错开一点）→ 页签（垫在卡面下，只露出顶上一截）
    // → 接触影 → 卡面。底下的纸是框里卡的卡面色：第 i 张取第 i 种，不够的用 sheet。
    sheet::under(out, r, radius, &elev.shadow2, d, elev.shadow2.color.alpha(o));
    let back = theme.color(&c.sheet, tint);
    for (i, &[down, inset, shift]) in c.sheets.iter().enumerate().rev() {
        let (down, inset, shift) = (down * deco, inset * deco, shift * deco);
        let s: Rect = [r[0] + inset + shift, r[1] + inset + down, r[2] - inset + shift, r[3] - inset + down];
        let sr = (radius - inset).max(0.0);
        sheet::under(out, s, sr, &c.sheet_shadow, d, c.sheet_shadow.color.alpha(o));
        sheet::face(out, s, [sr, corner], faces.get(i).copied().unwrap_or(back), &elev.bevel, &WellStyle::default(), d, o);
    }
    let [tx, tw, th, tr] = c.tab.map(|v| v * deco);
    if tw > 0.0 && th > 0.0 {
        let color = theme.color(&c.tab_color, tint);
        out.push(Prim::Fill { rect: [r[0] + tx, r[1] - th, r[0] + tx + tw, r[1] + th], radius: tr, corner: 1.0, color: color.alpha(o) });
    }
    sheet::under(out, r, radius, &elev.shadow, d, elev.shadow.color.alpha(o));
    // 卡面是纸；上部是封面：有照片铺照片，没有铺区域淡底 + 居中的图标（和照片封面同一个构图，大块小块都一样认）。字区是封面下面那截纸。
    sheet::face(out, r, [radius, corner], theme.color(&c.face, p.tint), &elev.bevel, &WellStyle::default(), d, o);
    let cover = [r[0], r[1], r[2], r[1] + h * c.photo];
    out.push(Prim::Clip { rect: r, radius, corner });
    if let Some(src) = p.cover {
        out.push(Prim::Fill { rect: cover, radius: 0.0, corner: 1.0, color: c.photo_fill.alpha(o) });
        out.push(Prim::Image { rect: cover, src: src.clone(), alpha: o });
    } else {
        out.push(Prim::Fill { rect: cover, radius: 0.0, corner: 1.0, color: theme.color(&c.base, tint).alpha(o) });
    }
    out.push(Prim::Unclip);
    if p.cover.is_none() {
        icon(out, p, theme, cover);
    }
    label(out, p, theme, [r[0], cover[3], r[2], r[3]]);
}

/// 封面上居中的图标：边长 glyph[0] × 封面短边，最大 glyph[2] 屏上像素（大块上不放一枚巨大的线图），小于 name_min 不画。
fn icon(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme, area: Rect) {
    let c = &p.look.cover;
    let Some(g) = theme.doodle.get(p.look.glyph.as_deref().unwrap_or(&c.icon)) else { return };
    let d = p.dpr;
    let size = ((area[2] - area[0]).min(area[3] - area[1]) * c.glyph[0]).min(c.glyph[2] * d);
    if size < c.name_min * d {
        return;
    }
    let ink = theme.color(&c.glyph_color, p.tint).alpha(p.opacity);
    let at = [(area[0] + area[2] - size) / 2.0, (area[1] + area[3] - size) / 2.0];
    doodle::paint(out, g, at, size, &doodle::Ink { ink, paper: [0.0; 4], tint: None, width: c.glyph[1] * d });
}

/// 字区 area（物理像素）里竖着排一组：区域名（只写"·"前那段）可以折成几行，每行居中；张数小字在名字下面居中。
/// 字号取整组放得进字区（宽 fit[0]、高 fit[1]，名字不截字）的最大整数字号，不设上限：什么都不探出卡边，大块大字。
/// 从 [lod] read 往上二分（字越大越放不下）；read 都放不下就不写。整数字号让排版缓存按字号分、缩放时不每帧重排。
fn label(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme, area: Rect) {
    let c = &p.look.cover;
    let (n, k) = (&c.name, &c.count);
    let name = p.name.split('·').next().unwrap_or(p.name).trim();
    if name.is_empty() {
        return;
    }
    let count = (p.count > 0).then(|| p.count.to_string());
    let d = p.dpr;
    let (w, h) = ((area[2] - area[0]) / d * c.fit[0], (area[3] - area[1]) / d * c.fit[1]);
    let bare: String = name.split_whitespace().collect();
    // 名字 px 时整组的排法：（名字的行, 整组高）；放不下返回 None。高都是逻辑像素。
    let lay = |px: f32| {
        let rows = measure::wrap(name, px, n.tracking, w, n.max_lines as usize + 1);
        let whole = rows.len() <= n.max_lines as usize && rows.concat().split_whitespace().collect::<String>() == bare && rows.iter().all(|r| measure::width(r, px, n.tracking) <= w);
        let tall = rows.len() as f32 * n.line(px / n.size) + count.as_ref().map_or(0.0, |_| c.apart * px + k.line(px / n.size));
        (whole && tall <= h).then_some((rows, tall))
    };
    // 字号不会超过字区的高：上界取它，二分找放得进的最大整数字号。
    let (mut lo, mut hi) = (theme.lod.read.ceil() as u32, h.floor() as u32);
    if lo > hi || lay(lo as f32).is_none() {
        return;
    }
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if lay(mid as f32).is_some() { lo = mid } else { hi = mid - 1 }
    }
    let px = lo as f32;
    let Some((rows, tall)) = lay(px) else { return };
    // 折成几行时各行差不多长（measure.rs `balanced`）。
    let rows = if rows.len() > 1 { measure::balanced(name, px, n.tracking, w, rows.len()) } else { rows };
    // s：一个样式单位多少物理像素（名字按算出的字号，张数照两个字号的比例跟着缩）。
    let (s, cx) = (px / n.size * d, (area[0] + area[2]) / 2.0);
    let mut y = (area[1] + area[3]) / 2.0 - tall * d / 2.0;
    for row in rows {
        let x = cx - measure::width(&row, n.size, n.tracking) * s / 2.0;
        frame::text(out, vec![row], n, p.opacity, [x, y], s);
        y += n.line(s);
    }
    if let Some(t) = count {
        let x = cx - measure::width(&t, k.size, k.tracking) * s / 2.0;
        frame::text(out, vec![t], k, p.opacity, [x, y + c.apart * px * d], s);
    }
}
