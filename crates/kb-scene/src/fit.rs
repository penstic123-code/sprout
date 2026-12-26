//! 卡多高（design/canvas-objects.md「卡多高」）：唯一的规则。宽是实例写的或皮肤的；手动改过大小的普通卡按指定高度预览，
//! 否则量内容——标题、正文、图片槽，图按它自己的比例整张放下（slots::natural，和画的时候同一份量法）。
//! 白板的空间（space.rs）、画、点中、选中框、框的外框、拖手柄都取这一个结果，不另算。

use kb_domain::{Instance, Node, instance::AUTO_H};
use kb_theme::{Lod, NodeStyle, Skin, Theme};

use crate::{basis::Basis, content::Content, looks::Looks, marks::Handles, measure, painter::Painter, slots};

/// 这张卡此刻多大（局部单位）。style 是它卡片级的目标样式（含它自己的样式覆盖），own 是实例的 `size`。
/// 宽：拉过宽（写了 own）用拉的；没拉过的纯文字卡随字变宽（`grown_width`），带图、清单、公式的用皮肤的宽。
/// 普通文字笔记自动尺寸按内容面积分配宽高，超过上限以省略号收尾。就地编辑时临时展开。
pub fn size(theme: &Theme, style: &NodeStyle, skin: &Skin, c: &Content, kind: &str, own: Option<[f64; 2]>) -> [f64; 2] {
    // 松手后布局、命中、拖动预览必须是同一个矩形。照片和自由文字的旧数据里也可能有高度，仍按内容量。
    if let Some([w, h]) = own && h > AUTO_H && Handles::of(kind) == Handles::All {
        return [w, if c.editing { h.max(natural(theme, style, skin, c, w)) } else { h }];
    }
    if kind == "note" && !c.editing && c.grows() && c.ink.is_empty() && !c.body.is_empty() {
        let [max_w, max_h] = theme.edit.preview_size;
        if let Some([w, _]) = own {
            return [w, natural(theme, style, skin, c, w).min(max_h)];
        }
        let pad = 2.0 * (style.padding + slots::inset(style.radius));
        let body = &style.body;
        let area = c.body.split('\n').map(|line| {
            measure::width(line, body.size, body.tracking).max(body.size) * body.line(1.0)
        }).sum::<f32>();
        let aspect = theme.edit.preview_aspect;
        let estimated = (f64::from(area) * aspect).sqrt() + f64::from(pad);
        let mut w = grown_width(theme, style, c).max(estimated).min(max_w);
        let mut h = natural(theme, style, skin, c, w);
        if w < max_w && h * aspect > w {
            w = (h * w * aspect).sqrt().min(max_w);
            h = natural(theme, style, skin, c, w);
        }
        return [w, h.min(max_h)];
    }
    let w = match own {
        Some([w, _]) => w,
        None if c.grows() => grown_width(theme, style, c),
        None => f64::from(style.size[0]),
    };
    [w, natural(theme, style, skin, c, w)]
}

/// 没拉过宽的卡多宽：最长的一行字（标题按标题字号、正文按正文字号，不折行量）加上两边内边距和圆角缩进，
/// 字栏封顶 [edit] grow 个标题字号（再长就折行、往下长），不窄于 [edit] min_card 的宽。量法同 measure（slots::natural 折行用的那一份）。
fn grown_width(theme: &Theme, style: &NodeStyle, c: &Content) -> f64 {
    let widest = |s: &str, ts: &kb_theme::TextStyle| s.split('\n').map(|l| measure::width(l, ts.size, ts.tracking)).fold(0.0, f32::max);
    let (t, b) = (&style.title, &style.body);
    let text = widest(theme.shown_title(&c.title).0, t).max(widest(&c.body, b)).min(theme.edit.grow * t.size);
    // 多留一个像素：折行的宽按位截过（measure::wrap 记忆键），正好等宽的一行会被折下去。
    let w = text + 1.0 + 2.0 * (style.padding + slots::inset(style.radius));
    f64::from(w).max(theme.edit.min_card[0])
}

/// 同 `size`，样式按这张卡自己查（界面上一次性的问：边改边长、拉完手柄）。宽给了就按那个宽。
pub fn of(theme: &Theme, basis: &Basis, inst: &Instance, node: &Node, c: &Content, w: Option<f64>) -> [f64; 2] {
    let mut looks = Looks::default();
    let (style, skin, _) = looks.get(theme, Lod::Card, basis, inst, node, [false; 3]);
    let own = match (inst.size, w) {
        (Some([_, h]), Some(w)) => Some([w, h]),
        (None, Some(w)) => Some([w, AUTO_H]),
        (own, None) => own,
    };
    size(theme, &style, skin, c, &node.kind, own)
}

/// 边改边长：输入框里的字（还没保存）排成的卡面（`Content::typing`）和它放在这张卡上多大。编辑框的位置（node.rs `edit_box`）也按这份卡面排。
pub fn typing(theme: &Theme, basis: &Basis, inst: &Instance, node: &Node, title: &str, body: &str) -> (Content, [f64; 2]) {
    let c = Content::typing(title, body, basis.contents.get(&node.id));
    let size = of(theme, basis, inst, node, &c, None);
    (c, size)
}

/// 内容在宽 w 时自然要多高（世界单位）。
fn natural(theme: &Theme, style: &NodeStyle, skin: &Skin, c: &Content, w: f64) -> f64 {
    let mut out = Vec::new();
    let mut p = Painter::new(&mut out, theme, 1.0, 1.0, 0, 1.0, [0.0, 0.0]);
    p.dry = true;
    f64::from(slots::natural(&mut p, style, skin, c, w as f32))
}

/// kind 的卡（无样式覆盖）在宽 w 时的高：离屏截图搭场景用。aspect = 图的宽 / 高。
pub fn height(theme: &Theme, kind: &str, title: &str, body: &str, w: f64, aspect: Option<f64>) -> f64 {
    let look = theme.look(Lod::Card, kind, &[], None, None, &[]);
    let mut c = Content::parse(title, body, 0);
    c.aspect = aspect.map(|a| a as f32);
    natural(theme, &look.style, look.skin, &c, w)
}

/// kind 的卡默认多宽（皮肤卡片级的宽，世界单位）。
pub fn width(theme: &Theme, kind: &str) -> f64 {
    f64::from(theme.look(Lod::Card, kind, &[], None, None, &[]).style.size[0])
}

/// 图片放上白板时的宽（世界单位）：图自己的像素宽，夹在 [photo] drop 里。
pub fn drop_width(theme: &Theme, pixels: u32) -> f64 {
    let [lo, hi] = theme.photo.drop;
    f64::from(pixels).clamp(lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme() -> Theme {
        kb_theme::load(&[]).unwrap()
    }

    fn card(theme: &Theme, kind: &str, title: &str, body: &str, aspect: Option<f32>, own: Option<[f64; 2]>) -> [f64; 2] {
        let look = theme.look(Lod::Card, kind, &[], None, None, &[]);
        let mut c = Content::parse(title, body, 0);
        c.aspect = aspect;
        size(theme, &look.style, look.skin, &c, kind, own)
    }

    #[test]
    fn height_follows_content_until_dragged() {
        let t = theme();
        let short = card(&t, "note", "标题", "一行", None, None);
        let long = card(&t, "note", "标题", "一行\n二行\n三行\n四行", None, None);
        assert!(long[1] > short[1], "多写几行就长高：{short:?} {long:?}");
        // 只改了宽（高是 AUTO_H）仍跟内容；拉过高的就用拉的。
        assert_eq!(card(&t, "note", "标题", "一行", None, Some([300.0, AUTO_H]))[0], 300.0);
        assert_eq!(card(&t, "note", "标题", "一行", None, Some([300.0, 500.0])), [300.0, 500.0]);
        // 照片、自由文字没有上下手柄：存着的高是老数据，照样跟内容。
        assert!(card(&t, "text", "", "一行", None, Some([280.0, 900.0]))[1] < 900.0);
    }

    #[test]
    fn automatic_note_preview_scales_and_caps_without_limiting_manual_sizes() {
        let t = theme();
        let note = |n| card(&t, "note", "笔记", &"不同长度的正文".repeat(n), None, None);
        let small = note(1);
        let medium = note(20);
        let large = note(900);
        assert!(small[0] < medium[0] && medium[0] < large[0], "{small:?} {medium:?} {large:?}");
        assert_eq!(large, t.edit.preview_size);
        assert_eq!(card(&t, "note", "笔记", "几句话", None, Some([700.0, 500.0])), [700.0, 500.0]);
    }

    #[test]
    fn resizing_keeps_the_preview_and_editing_does_not_overwrite_it() {
        let t = theme();
        let body = "这是有空格的 mixed English 笔记正文。".repeat(180);
        let manual = [240.0, 152.0];
        let own = Some(manual);
        assert_eq!(card(&t, "note", "标题", &body, None, own), manual);
        let width_only = card(&t, "note", "标题", &body, None, Some([manual[0], AUTO_H]));
        assert_eq!(width_only, [manual[0], t.edit.preview_size[1]]);
        let look = t.look(Lod::Card, "note", &[], None, None, &[]);
        let typing = Content::typing("标题", &body, None);
        let edit = size(&t, &look.style, look.skin, &typing, "note", own);
        assert!(edit[1] > t.edit.preview_size[1], "编辑时应能看到全文");
        assert_eq!(card(&t, "note", "标题", &body, None, own), manual);
        assert_eq!(card(&t, "note", "标题", &body, None, None), t.edit.preview_size);
    }

    #[test]
    fn photo_matches_its_image() {
        let t = theme();
        // 满版照片：图从卡顶铺到两边，卡高 - 页脚以下 = 宽 / 比例，换个比例高跟着换。
        let wide = card(&t, "photo", "图", "![](a.png)", Some(2.0), Some([300.0, AUTO_H]));
        let tall = card(&t, "photo", "图", "![](a.png)", Some(0.5), Some([300.0, AUTO_H]));
        assert!((tall[1] - wide[1] - (600.0 - 150.0)).abs() < 1.0, "{wide:?} {tall:?}");
        // 普通卡里的图也按比例要高：卡跟着长。
        let note = card(&t, "note", "图", "![](a.png)", Some(0.5), None);
        let flat = card(&t, "note", "图", "![](a.png)", Some(4.0), None);
        assert!(note[1] > flat[1] + 200.0, "{note:?} {flat:?}");
    }

    #[test]
    fn drop_width_is_clamped_pixels() {
        let t = theme();
        let [lo, hi] = t.photo.drop;
        assert_eq!(drop_width(&t, 10), lo);
        assert_eq!(drop_width(&t, 100_000), hi);
        assert_eq!(drop_width(&t, ((lo + hi) / 2.0) as u32), ((lo + hi) / 2.0).floor());
    }
}
