//! 皮肤小样：一张小卡（字是主题 [paint] sample，缩得只剩排版的灰度），按卡片的真实画法（node.rs → sheet.rs）缩进给定的框里。
//! 调色盘的皮肤那一组用它（kb-app paint_bar.rs 画一次缓存起来，kb-ui chip.rs 摆），所以小样和白板上换了皮肤的卡是同一个样子。

use kb_theme::{Lod, NodePatch, Theme};

use crate::{
    content::Content,
    draw::{Prim, Rect},
    node::NodeView,
};

/// 功能 kind 的卡换成皮肤 skin（None = 功能的默认皮肤）后的样子，整张纸缩进 rect（屏幕像素）、居中；不歪。
pub fn paint(out: &mut Vec<Prim>, theme: &Theme, kind: &str, skin: Option<&str>, rect: Rect, dpr: f32, seed: u64) {
    let patch = NodePatch { skin: skin.map(Into::into), ..Default::default() };
    let look = theme.look(Lod::Card, kind, &[], Some(&patch), None, &[]);
    let mut style = look.style;
    style.tilt = 0.0;
    style.lift = 0.0;
    // 小样只有两行字，纸不必满高：比块的形状高的纸按块的宽高比截短（不加长），同样的宽能缩得大一点、字更黑。
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    style.size[1] = style.size[1].min(style.size[0] * h / w);
    // 卡片级 fixed = 0：一个样式单位 = zoom × dpr 屏幕像素，取能整张放进 rect 的那个 zoom。
    let zoom = (w / style.size[0]).min(h / style.size[1]) / dpr;
    // 小样缩到 k ≈ 0.2，纸的厚度和纸外缘不到半个像素，会被 sheet.rs 当成看不见省掉，白纸在桌面色的底上就托不出来。
    // 只在小样里给这两样保底一个屏幕像素（白板远看照旧省掉）；皮肤本来没有的（宽 / 厚为 0）不添。
    let px = 1.0 / (zoom * dpr);
    for v in [&mut style.thick.dy, &mut style.edge.width] {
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
        font: &g.font,
        font_mono: &g.font_mono,
        pencil: &theme.pencil,
        doodles: &theme.doodle,
        seed,
        editing: false,
    }
    .paint(out);
}
