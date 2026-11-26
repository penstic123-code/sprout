//! 地图档的一叠（ui-redesign.md「远看规矩」细节档，restyle-v3.md 2.8；样子在主题 [frame.cover]）：
//! 正文在屏上小到 [lod] map 时，每个收起的框画成一叠卡（同闪卡牌组）——卡面 + 区域色页签 + 底下露出几张，盖住里面的卡。
//! 卡面是封面：框里有照片就把第一张铺在上部，没有就整张换成区域淡底 + 一枚区域线图；区域名只写"·"前那段，放在封面下方正中，
//! 字号按屏上像素、不超过方框宽。尺寸都是屏上像素（远看不随缩放变没），每叠十来个图元，和框里有多少张卡无关。
//! 只画，不判断哪一档（board.rs 定）；颜色全从主题取（令牌、区域色配方），深色桌面上纸仍是纸色。

use kb_theme::{Theme, WellStyle};

use crate::{
    doodle,
    draw::{Prim, Rect},
    frame::{self, Pivot},
    measure, sheet,
};

/// 画一叠：p.rect 是框在屏上的矩形（物理像素），收起和展开占同一块地。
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
    sheet::under(out, r, radius, &elev.shadow2, d, sheet::fade(elev.shadow2.color, o));
    let back = theme.color(&c.sheet, tint);
    for &[down, inset] in c.sheets.iter().rev() {
        let (down, inset) = (down * d, inset * d);
        let s: Rect = [r[0] + inset, r[1] + inset + down, r[2] - inset, r[3] - inset + down];
        let sr = (radius - inset).max(0.0);
        sheet::under(out, s, sr, &c.sheet_shadow, d, sheet::fade(c.sheet_shadow.color, o));
        out.push(Prim::Fill { rect: s, radius: sr, corner, color: sheet::fade(back, o) });
    }
    let [tx, tw, th, tr] = c.tab.map(|v| v * d);
    if tw > 0.0 && th > 0.0 {
        let color = theme.color(&c.tab_color, tint);
        out.push(Prim::Fill { rect: [r[0] + tx, r[1] - th, r[0] + tx + tw, r[1] + th], radius: tr, corner: 1.0, color: sheet::fade(color, o) });
    }
    sheet::under(out, r, radius, &elev.shadow, d, sheet::fade(elev.shadow.color, o));
    // 封面：有照片铺照片（卡面是纸色）；没有照片、框有区域色时卡面换成区域淡底 + 线图；什么都没有就是一张白卡 + 名字。
    let glyph = (p.cover.is_none() && p.tint.is_some()).then(|| &c.glyphs).filter(|g| !g.is_empty());
    let face = if glyph.is_some() { theme.color(&c.base, p.tint) } else { theme.color(&c.face, p.tint) };
    sheet::face(out, r, [radius, corner], face, &elev.bevel, &WellStyle::default(), d, o);
    let name_at = if let Some(src) = p.cover {
        let photo = [r[0], r[1], r[2], r[1] + h * c.photo];
        out.push(Prim::Clip { rect: r, radius, corner });
        out.push(Prim::Fill { rect: photo, radius: 0.0, corner: 1.0, color: sheet::fade(c.photo_fill, o) });
        out.push(Prim::Image { rect: photo, src: src.clone(), alpha: o });
        out.push(Prim::Unclip);
        c.name_at[0]
    } else if let Some(gs) = glyph {
        // 区域没有"图标"这一项数据：按框的种子从 glyphs 里挑一枚，同一个框总是同一枚。
        let [size, most, at, width] = c.glyph;
        let size = (size * d).min(w * most);
        let pos = [(r[0] + r[2] - size) / 2.0, r[1] + h * at - size / 2.0];
        // 矮的叠上线图会压到名字：线图的底边过了名字的顶就不画（认路先靠名字）。
        let name_top = r[1] + h * c.name_at[1] - c.name.size * c.name.line_height * d / 2.0;
        if let Some(g) = theme.doodle.get(&gs[(p.seed % gs.len() as u64) as usize]).filter(|_| pos[1] + size <= name_top) {
            let ink = sheet::fade(theme.color(&c.glyph_color, p.tint), o);
            doodle::paint(out, g, pos, size, &doodle::Ink { ink, paper: [0.0; 4], tint: None, width: width * d });
        }
        c.name_at[1]
    } else {
        c.name_at[1]
    };
    name(out, p, r[1] + h * name_at);
}

/// 区域名（只写"·"前那段）和后面的张数，水平居中、竖直中线在 cy。
/// 字号：name.size 屏上像素，不超过方框宽 fit[0] ÷（字数 + 2）、方框高 fit[1]；取整，排版缓存按字号分、缩放时不每帧重排。
fn name(out: &mut Vec<Prim>, p: &Pivot, cy: f32) {
    let c = &p.look.cover;
    let (n, k) = (&c.name, &c.count);
    let label = p.name.split('·').next().unwrap_or(p.name).trim();
    if label.is_empty() {
        return;
    }
    let (w, h) = ((p.rect[2] - p.rect[0]) / p.dpr, (p.rect[3] - p.rect[1]) / p.dpr);
    let chars = label.chars().count() as f32;
    let px = n.size.min(w * c.fit[0] / (chars + 2.0)).min(h * c.fit[1]).round();
    if px < 1.0 {
        return;
    }
    // 名字和张数的一个样式单位多少物理像素：名字按算出的字号，张数照两个字号的比例跟着缩。
    let s = px / n.size * p.dpr;
    let count = (p.count > 0).then(|| p.count.to_string());
    let nw = measure::width(label, n.size, n.tracking) * s;
    // 名字和张数之间的空：和托盘上方的区域名同一个比例（tab.gap 占区域名字号几成）。
    let gap = count.as_ref().map_or(0.0, |_| p.look.tab.gap / p.look.label.size * n.size * s);
    let cw = count.as_deref().map_or(0.0, |t| measure::width(t, k.size, k.tracking) * s);
    let x = (p.rect[0] + p.rect[2] - nw - gap - cw) / 2.0;
    let top = cy - n.size * n.line_height * s / 2.0;
    frame::text(out, vec![label.to_string()], n, p.opacity, [x, top], s);
    if let Some(t) = count {
        // 张数和名字同一条底线（同 frame.rs 的区域名）。
        let ky = top + (n.size * (n.line_height + 1.0) - k.size * (k.line_height + 1.0)) * s / 2.0;
        frame::text(out, vec![t], k, p.opacity, [x + nw + gap, ky], s);
    }
}
