//! 调色盘的小样，都按真实画法缩进给定的块里（kb-app paint_bar.rs 画一次缓存起来，kb-ui chip.rs 摆），所以小样和白板上是同一个样子：
//! 皮肤小样是一张小卡（字是主题 [paint] sample，缩得只剩排版的灰度，node.rs → sheet.rs）；
//! 选区里只有框时还有框皮肤（frame.rs）、纹理、留白三种。

use kb_theme::{Frame, FrameLine, Lod, NodePatch, Theme};

use crate::{
    content::Content,
    draw::{Prim, Rect},
    frame::{self, Pivot},
    node::NodeView,
    painter::Painter,
    pencil::Pen,
    sheet,
};

/// 功能 kind 的卡换成皮肤 skin（None = 功能的默认皮肤）后的样子，整张纸缩进 rect（屏幕像素）、居中。
pub fn paint(out: &mut Vec<Prim>, theme: &Theme, kind: &str, skin: Option<&str>, rect: Rect, dpr: f32, seed: u64) {
    let patch = NodePatch { skin: skin.map(Into::into), ..Default::default() };
    let look = theme.look(Lod::Card, kind, &[], Some(&patch), None, &[]);
    let mut style = look.style;
    style.lift = 0.0;
    // 小样只有两行字，纸不必满高：比块的形状高的纸按块的宽高比截短（不加长），同样的宽能缩得大一点、字更黑。
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    style.size[1] = style.size[1].min(style.size[0] * h / w);
    // 卡片级 fixed = 0：一个样式单位 = zoom × dpr 屏幕像素，取能整张放进 rect 的那个 zoom。
    let zoom = (w / style.size[0]).min(h / style.size[1]) / dpr;
    // 小样缩到 k ≈ 0.2，纸的棱和纸外缘不到半个像素，会被 sheet.rs 当成看不见省掉，白纸在桌面色的底上就托不出来。
    // 只在小样里给这两样保底一个屏幕像素（白板远看照旧省掉）；皮肤本来没有的（宽为 0）不添。
    let px = 1.0 / (zoom * dpr);
    for v in [&mut style.bevel.width, &mut style.edge.width] {
        if *v > 0.0 {
            *v = v.max(px);
        }
    }
    let [title, body] = &theme.paint.sample;
    let content = Content::parse(title, body, 0);
    let g = &theme.global;
    NodeView {
        style: &style,
        skin: look.skin,
        center: [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0],
        zoom,
        dpr,
        content: &content,
        kind_name: theme.kind_name(kind),
        sound: Default::default(),
        wave: &theme.wave,
        font: &g.font,
        font_mono: &g.font_mono,
        pencil: &theme.pencil,
        doodles: &theme.doodle,
        corner_min: theme.lod.corner * dpr,
        seed,
        editing: false,
    }
    .paint(out);
}

/// 框皮肤小样：框的样子 look 按 frame.rs 的画法缩到 [paint] frame_scale 成，名字（name，空 = 不写）写在上边线外，框占块里剩下的地方。
/// 名字写在小样里的第一行字 [paint] sample 的标题上；无背景那一格传 fill 透明的 look、名字空，只剩一圈边线。
pub fn frame(out: &mut Vec<Prim>, theme: &Theme, look: &Frame, name: &str, rect: Rect, dpr: f32, seed: u64) {
    let d = dpr * theme.paint.frame_scale;
    let l = &look.label;
    let top = if name.is_empty() { 0.0 } else { (look.tab.pad[1] + l.size * l.line_height) * d };
    let paper = theme.look(Lod::Card, "card", &[], None, None, &[]).style;
    let none = |_: usize| "";
    let pv = Pivot { rect: [rect[0], rect[1] + top, rect[2], rect[3]], look, name, tint: None, paper: &paper, entries: &[], count: 0, title: &none, cover: None, small: false, unit: d, opacity: 1.0, dpr: d, seed };
    frame::open(out, &pv, theme);
    if !name.is_empty() {
        frame::tab(out, &pv, theme);
    }
}

/// 纹理小样：一小方纸（卡片级的纸）。j 没有纸纹（restyle-v3.md 1.2），有纹、平两格现在一样；B4b 拿掉这两格时删掉它。
pub fn grain(out: &mut Vec<Prim>, theme: &Theme, rect: Rect, dpr: f32, seed: u64) {
    let s = theme.look(Lod::Card, "card", &[], None, None, &[]).style;
    let mut p = Painter {
        out,
        k: dpr,
        dpr,
        pencil: &theme.pencil,
        seed,
        opacity: 1.0,
        anchor: [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0],
        font: &theme.global.font,
        font_mono: &theme.global.font_mono,
        doodles: &theme.doodle,
        corner_min: theme.lod.corner * dpr,
        dry: false,
    };
    sheet::paint(&mut p, rect, &s, s.fill);
}

/// 留白小样：框的边线（[frame] 的线），里面一块纸色（[paint] blank）离边 inset × 短边。
pub fn pad(out: &mut Vec<Prim>, theme: &Theme, inset: f32, rect: Rect, dpr: f32, seed: u64) {
    let f = &theme.frame;
    let line = |out: &mut Vec<Prim>, r: Rect, st: &FrameLine| {
        Pen { pencil: &theme.pencil, color: theme.color(&st.color, None).0, width: st.width * dpr, dpr, seed }.border(out, r, f.radius * dpr, dpr, false, f.dash);
    };
    line(out, rect, &f.stroke);
    let m = inset * (rect[2] - rect[0]).min(rect[3] - rect[1]);
    let inner = [rect[0] + m, rect[1] + m, rect[2] - m, rect[3] - m];
    out.push(Prim::Fill { rect: inner, radius: f.radius * dpr, corner: 1.0, color: theme.paint.blank.0 });
    line(out, inner, &f.stroke);
}
