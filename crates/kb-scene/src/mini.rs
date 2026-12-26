//! 缩样卡（浮条"标题""类型"两组的选项，kb-ui capsule.rs 调）：一张真卡缩进胶囊。纸、卡面、页签、皮肤装饰（色带、引号、行号栏……）、
//! 功能记号（"完成"的勾）都是白板上那一份画法（node.rs `paint_mini`）；纸上写假字：标题一条粗条（荧光笔、下划线照 decor.rs 压在它下面），
//! 正文几道细线；装饰占去标题的（色带）标题条写在装饰让出的那一截里；大标题（slots::big_title）只一条居中的粗条、没有正文。
//! 新加一种皮肤或标题装饰不用改这里。尺寸、比例、墨取主题 [float_bar] mini。

use kb_theme::{NodeStyle, Rgba, Skin, Theme};

use crate::{
    content::Content,
    decor,
    draw::{Prim, Rect, centre},
    node::NodeView,
    slots,
};

/// 在 rect（物理像素）里画一张缩样卡：style、skin 是这张样卡合好的样子（调用方按选项合）。opacity 乘在整张上。
pub fn paint(out: &mut Vec<Prim>, theme: &Theme, style: &NodeStyle, skin: &Skin, rect: Rect, dpr: f32, opacity: f32) {
    let m = &theme.float_bar.mini;
    // 卡宽 m.card 个尺寸单位正好铺满 rect：k = 一个尺寸单位多少物理像素；高按 rect 的比例。
    let k = (rect[2] - rect[0]) / m.card;
    let mut s = *style;
    (s.fixed, s.scale, s.lift, s.opacity) = (0.0, 1.0, 0.0, style.opacity * opacity);
    s.size = [m.card, (rect[3] - rect[1]) / k];
    // 装饰在缩样里放大 m.decor 倍：装饰的尺寸都取 band（引号字号、色带高、行号栏宽），行号用 tag 字号；只放大缩样，不碰白板上的卡。
    (s.band, s.tag.size) = (s.band * m.decor, s.tag.size * m.decor);
    let content = Content::parse("", "", 0);
    let view = NodeView { style: &s, skin, center: centre(rect), zoom: k / dpr, dpr, content: &content, kind_name: "", sound: Default::default(), theme, seed: 0, editing: false, missing: false };
    let (paper, area, claimed) = view.paint_mini(out);
    let tb = slots::text_box(&s, area, k);
    let col = tb[2] - tb[0];
    let ink = |c: Rgba, a: f32| c.alpha(a * s.opacity);
    let title = ink(s.title.color, m.ink[0]);
    if slots::big_title(skin) {
        let len = m.big[0] * col;
        let mid = (tb[1] + tb[3]) / 2.0;
        bar(out, (tb[0] + tb[2] - len) / 2.0, mid, len, m.big[1] * k, title);
        return;
    }
    // 标题行框：装饰占去标题的写在纸顶到内容区顶那一截的正中，否则在字栏顶。
    let lh = s.title.line(k);
    let top = if claimed { (paper[1] + area[1] - lh) / 2.0 } else { tb[1] };
    let len = m.title[0] * col;
    decor::line_marks(out, &s.hl, [tb[0], len], [top, lh], k, s.opacity);
    bar(out, tb[0], top + lh / 2.0, len, m.title[1] * k, title);
    // 正文细线：一行一道，行距同卡上的正文，排到字栏底为止。
    let (body, line) = (ink(s.body.color, m.ink[1]), s.body.line(k));
    let first = top + lh + slots::gap(s.padding * k);
    for (i, frac) in m.lines.iter().enumerate() {
        let mid = first + line * (i as f32 + 0.5);
        if mid + line / 2.0 > tb[3] {
            break;
        }
        bar(out, tb[0], mid, frac * col, m.body * k, body);
    }
}

/// 一条假字：左端 x、竖直居中在 mid、长 len、粗 thick（圆头）。
fn bar(out: &mut Vec<Prim>, x: f32, mid: f32, len: f32, thick: f32, color: [f32; 4]) {
    out.push(Prim::Fill { rect: [x, mid - thick / 2.0, x + len, mid + thick / 2.0], radius: thick / 2.0, corner: 1.0, color });
}
