//! 放进画布的对象该多大（design/canvas-objects.md「数据」实例尺寸）：自由文字定了宽、高由文字算；
//! 照片定了宽、高按画面比例加上图下面那几槽（标题、横线）要的高。量法和画的时候同一份（slots::natural），
//! 所以写进 instance.size 的高正好装下内容，照片的图正好是那个比例（皮肤 grow）。

use kb_theme::{Lod, Theme};

use crate::{content::Content, painter::Painter, slots};

/// kind 的卡在宽 w（世界单位）时的高。aspect = 图的宽 / 高：给了就是照片，图片槽按它算高；不给只量文字。
pub fn height(theme: &Theme, kind: &str, title: &str, body: &str, w: f64, aspect: Option<f64>) -> f64 {
    let look = theme.look(Lod::Card, kind, &[], None, None, &[]);
    let (s, skin) = (&look.style, look.skin);
    let mut out = Vec::new();
    let mut p = Painter {
        out: &mut out,
        k: 1.0,
        dpr: 1.0,
        pencil: &theme.pencil,
        seed: 0,
        opacity: 1.0,
        anchor: [0.0, 0.0],
        font: &theme.global.font,
        font_mono: &theme.global.font_mono,
        doodles: &theme.doodle,
        corner_min: theme.lod.corner,
        dry: true,
    };
    let c = Content::parse(title, body, 0);
    let text = slots::natural(&mut p, s, skin, &c, w as f32) as f64;
    match aspect {
        Some(a) => text + slots::gap(s.padding) as f64 + (w - s.padding as f64 * 2.0) / a,
        None => text,
    }
}

/// kind 的卡默认多宽（皮肤卡片级的宽，世界单位）：放进来时按它定宽。
pub fn width(theme: &Theme, kind: &str) -> f64 {
    theme.look(Lod::Card, kind, &[], None, None, &[]).style.size[0] as f64
}
