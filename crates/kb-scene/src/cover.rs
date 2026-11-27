//! 地图档的一叠（ui-redesign.md「远看规矩」细节档，restyle-v3.md 2.8；样子在主题 [frame.cover]）：
//! 正文在屏上小到 [lod] map 时，每个收起的框画成一叠卡（同闪卡牌组）——卡面 + 区域色页签 + 底下露出几张，盖住里面的卡。
//! 一叠摆在框的中心、缩进屏上一个固定大小的方框（`place`）：区域再大，一进这一档也是一叠，不是盖满屏幕的大淡卡。
//! 卡面是封面：框里有照片就把第一张铺在上部，没有就整张换成区域淡底；字区里横竖居中竖排一组"图标 / 名字（可折行）/ 张数"，
//! 名字只写"·"前那段，字号按屏上像素、取放得进卡面的最大一档，什么都不探出卡边。尺寸都是屏上像素（远看不随缩放变没），每叠十来个图元，和框里有多少张卡无关。
//! 只画，不判断哪一档（board.rs 定）；颜色全从主题取（令牌、区域色配方），深色桌面上纸仍是纸色。

use kb_theme::{Theme, WellStyle, theme::FrameCover};

use crate::{
    doodle,
    draw::{Prim, Rect},
    frame::{self, Pivot},
    measure, sheet,
};

/// 一叠在屏上的位置：框在屏上的矩形 frame（物理像素）按长宽比缩进 max，中心不动；框比 max 小就原样。
/// 命中、连线端点也用它（board/cards.rs），点得到的就是看得见的那一叠。
pub fn place(frame: Rect, c: &FrameCover, dpr: f32) -> Rect {
    let (w, h) = (frame[2] - frame[0], frame[3] - frame[1]);
    let s = (c.max[0] * dpr / w).min(c.max[1] * dpr / h).min(1.0);
    let ([cx, cy], [hw, hh]) = ([(frame[0] + frame[2]) / 2.0, (frame[1] + frame[3]) / 2.0], [w * s / 2.0, h * s / 2.0]);
    [cx - hw, cy - hh, cx + hw, cy + hh]
}

/// 画一叠：p.rect 是 `place` 给的那一块（物理像素）。
pub fn stack(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme) {
    let c = &p.look.cover;
    let (r, d, o) = (p.rect, p.dpr, p.opacity);
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    if w <= 0.0 || h <= 0.0 || o <= 0.0 {
        return;
    }
    let tint = p.tint.or(theme.global.tint.as_deref());
    let elev = theme.elev.get(&c.elev).cloned().unwrap_or_default();
    let radius = (c.radius * d).min(w / 2.0).min(h / 2.0);
    let corner = sheet::corner(c.corner, radius, r, theme.lod.corner * d);
    // 从下往上：整叠的环境影 → 底下露出的纸（最下面的先画，各带一层贴着的影）→ 页签（垫在卡面下，只露出顶上一截）→ 接触影 → 卡面。
    sheet::under(out, r, radius, &elev.shadow2, d, elev.shadow2.color.alpha(o));
    let back = theme.color(&c.sheet, tint);
    for &[down, inset] in c.sheets.iter().rev() {
        let (down, inset) = (down * d, inset * d);
        let s: Rect = [r[0] + inset, r[1] + inset + down, r[2] - inset, r[3] - inset + down];
        let sr = (radius - inset).max(0.0);
        sheet::under(out, s, sr, &c.sheet_shadow, d, c.sheet_shadow.color.alpha(o));
        out.push(Prim::Fill { rect: s, radius: sr, corner, color: back.alpha(o) });
    }
    let [tx, tw, th, tr] = c.tab.map(|v| v * d);
    if tw > 0.0 && th > 0.0 {
        let color = theme.color(&c.tab_color, tint);
        out.push(Prim::Fill { rect: [r[0] + tx, r[1] - th, r[0] + tx + tw, r[1] + th], radius: tr, corner: 1.0, color: color.alpha(o) });
    }
    sheet::under(out, r, radius, &elev.shadow, d, elev.shadow.color.alpha(o));
    // 封面：有照片铺照片（卡面是纸色），字区是照片下面那截；没有照片、框有区域色时卡面换成区域淡底，字区是整张卡面。
    let face = if p.cover.is_none() && p.tint.is_some() { theme.color(&c.base, p.tint) } else { theme.color(&c.face, p.tint) };
    sheet::face(out, r, [radius, corner], face, &elev.bevel, &WellStyle::default(), d, o);
    let top = if let Some(src) = p.cover {
        let photo = [r[0], r[1], r[2], r[1] + h * c.photo];
        out.push(Prim::Clip { rect: r, radius, corner });
        out.push(Prim::Fill { rect: photo, radius: 0.0, corner: 1.0, color: c.photo_fill.alpha(o) });
        out.push(Prim::Image { rect: photo, src: src.clone(), alpha: o });
        out.push(Prim::Unclip);
        photo[3]
    } else {
        r[1]
    };
    label(out, p, theme, [r[0], top, r[2], r[3]]);
}

/// 字区 area（物理像素）里竖着排一组：图标在上、居中；区域名（只写"·"前那段）可以折成几行，每行居中；张数小字在名字下面居中。
/// 字号从 name.size 往下试，取整组放得进字区（宽 fit[0]、高 fit[1]，名字不截字）的最大整数字号：什么都不探出卡边。
/// 字号小于 name_min 时先不画图标，把地方让给字；整数字号让排版缓存按字号分、缩放时不每帧重排。
fn label(out: &mut Vec<Prim>, p: &Pivot, theme: &Theme, area: Rect) {
    let c = &p.look.cover;
    let (n, k) = (&c.name, &c.count);
    let name = p.name.split('·').next().unwrap_or(p.name).trim();
    if name.is_empty() {
        return;
    }
    let glyph = theme.doodle.get(p.look.glyph.as_deref().unwrap_or(&c.icon));
    let count = (p.count > 0).then(|| p.count.to_string());
    let d = p.dpr;
    let (w, h) = ((area[2] - area[0]) / d * c.fit[0], (area[3] - area[1]) / d * c.fit[1]);
    let bare: String = name.split_whitespace().collect();
    // 名字 px 时整组的排法：（是否画图标, 名字的行, 整组高）；放不下返回 None。高都是逻辑像素。
    let lay = |px: f32| {
        let rows = measure::wrap(name, px, n.tracking, w, n.max_lines as usize + 1);
        let whole = rows.len() <= n.max_lines as usize && rows.concat().split_whitespace().collect::<String>() == bare && rows.iter().all(|r| measure::width(r, px, n.tracking) <= w);
        let icon = glyph.is_some() && px >= c.name_min;
        let tall = rows.len() as f32 * n.line(px / n.size) + if icon { (c.glyph[0] + c.apart) * px } else { 0.0 } + count.as_ref().map_or(0.0, |_| c.apart * px + k.line(px / n.size));
        (whole && tall <= h).then_some((icon, rows, tall))
    };
    let Some((px, (icon, mut rows, tall))) = (1..=n.size as u32).rev().find_map(|px| lay(px as f32).map(|l| (px as f32, l))) else { return };
    // 折成几行时把行宽收到刚好还是这么多行：各行差不多长（"生活与 / 健康"，不是"生活与健 / 康"）。
    if rows.len() > 1 {
        let (lines, step) = (rows.len(), px / 2.0);
        let mut ww = measure::width(name, px, n.tracking) / lines as f32;
        while ww < w {
            let try_rows = measure::wrap(name, px, n.tracking, ww, lines + 1);
            if try_rows.len() <= lines && try_rows.iter().all(|r| measure::width(r, px, n.tracking) <= ww) {
                rows = try_rows;
                break;
            }
            ww += step;
        }
    }
    // s：一个样式单位多少物理像素（名字按算出的字号，张数照两个字号的比例跟着缩）。
    let (s, cx) = (px / n.size * d, (area[0] + area[2]) / 2.0);
    let mut y = (area[1] + area[3]) / 2.0 - tall * d / 2.0;
    if let (true, Some(g)) = (icon, glyph) {
        let size = c.glyph[0] * px * d;
        let ink = theme.color(&c.glyph_color, p.tint).alpha(p.opacity);
        doodle::paint(out, g, [cx - size / 2.0, y], size, &doodle::Ink { ink, paper: [0.0; 4], tint: None, width: c.glyph[1] * d });
        y += size + c.apart * px * d;
    }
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
