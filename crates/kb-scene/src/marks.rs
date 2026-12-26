//! 白板编辑的记号（ui-redesign.md「白板编辑规矩」）：选中光晕、手柄、框选框、对齐细线、改大小时指针旁的"宽 × 高"小签。
//! 都是屏上大小不变的界面记号（乘 dpr，不乘缩放），数在主题 [edit] 和 [state.selected] glow。
//! 手柄的位置只在这里算一处：画（`paint`）和按（`handle_at`，kb-app 手势）用同一份。

use kb_theme::{Doodles, EditRule, GlowStyle, Theme};

use crate::{
    doodle,
    draw::{Align, Point, Prim, Rect, Text, contains, inset},
    measure,
    pencil::ring,
};

/// 四角手柄的行为：普通卡指定宽高，照片和视频锁比例，自由文字只改宽、高跟着字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handles {
    All,
    Corners,
    Width,
}

/// 手柄 = 每轴 -1 起边 / 1 止边，只留四个角（四边中点专给连线点，不重叠）。
const CORNERS: [[i8; 2]; 4] = [[-1, -1], [1, -1], [1, 1], [-1, 1]];

/// 自由文字的功能名（design/canvas-objects.md「数据」）：只有正文，标题取第一行。
pub const TEXT: &str = "text";

impl Handles {
    /// 这个功能的卡给哪些手柄（ui-redesign.md「白板编辑规矩」手柄）。卡多高（fit.rs）也认它：只有 `All` 的卡能手拉高。
    pub fn of(kind: &str) -> Handles {
        use kb_domain::media::Media;
        match kind {
            TEXT => Handles::Width,
            k if k == Media::Image.kind() || k == Media::Video.kind() => Handles::Corners,
            _ => Handles::All,
        }
    }

    /// 这一组里有没有 h。
    pub fn has(self, h: [i8; 2]) -> bool {
        match self {
            Handles::All | Handles::Corners | Handles::Width => h[0] != 0 && h[1] != 0,
        }
    }
}

/// 手柄中心落在外框的哪一点。
fn spot(r: Rect, h: [i8; 2]) -> Point {
    let pick = |a: usize| match h[a] {
        -1 => r[a],
        1 => r[a + 2],
        _ => (r[a] + r[a + 2]) / 2.0,
    };
    [pick(0), pick(1)]
}

/// 外框 r 上此刻露出来的手柄（只留四个角）。
fn shown(_r: Rect, set: Handles, _e: &EditRule, _dpr: f32) -> impl Iterator<Item = [i8; 2]> {
    CORNERS.into_iter().filter(move |h| set.has(*h))
}

/// 指针在不在这张卡上（四周再放宽半个抓取范围，够得着角上的手柄）：手柄只在悬停时出，平时选中只有光晕。
pub fn hovering(r: Rect, p: Point, e: &EditRule, dpr: f32) -> bool {
    contains(inset(r, -e.grab * dpr / 2.0), p)
}

/// 按在哪个手柄上（抓取范围是 [edit] grab 见方，角先于边）；都不在就是 None。
pub fn handle_at(r: Rect, set: Handles, p: Point, e: &EditRule, dpr: f32) -> Option<[i8; 2]> {
    let g = e.grab * dpr / 2.0;
    shown(r, set, e, dpr).find(|h| {
        let c = spot(r, *h);
        (p[0] - c[0]).abs() <= g && (p[1] - c[1]).abs() <= g
    })
}

/// 这个光晕画不画（模糊大于 0、颜色没淡没）：平时（没选中）样式是空的。要先量字、量框才能画光晕的调用方先问它，不白量。
pub fn lit(s: &GlowStyle, locked: bool, o: f32) -> bool {
    let color = if locked { s.faint } else { s.color };
    s.blur > 0.0 && color.0[3] * o > 0.0
}

/// 选中光晕：纸四周向外 spread、模糊 blur 的一圈柔光（不描线，纸质感只用柔和阴影），锁住的换更淡的色、右上角外一枚小锁。
/// 光晕的圆角 = 纸的屏上圆角 + 外扩；corner（角形）只有画线才用得上，阴影按圆弧走。
/// rect、radius 是纸的屏幕矩形和屏上圆角；o 乘在颜色上（卡淡出时跟着淡）。
pub fn glow(out: &mut Vec<Prim>, rect: Rect, radius: f32, s: &GlowStyle, locked: bool, doodles: &Doodles, dpr: f32, o: f32) {
    if !lit(s, locked, o) {
        return;
    }
    let color = if locked { s.faint } else { s.color };
    let (blur, spread) = (s.blur * dpr, s.spread * dpr);
    let r = [rect[0] - spread, rect[1] - spread, rect[2] + spread, rect[3] + spread];
    out.push(Prim::Shadow { rect: r, radius: radius + spread, blur, color: color.alpha(o) });
    let size = s.lock * dpr;
    if locked && size > 0.0
        && let Some(d) = doodles.get("lock")
    {
        let at = [r[2] - size, r[1] - size - spread];
        doodle::paint(out, d, at, size, &doodle::Ink { ink: s.color.alpha(o), paper: [0.0; 4], tint: None, width: s.lock_width * dpr });
    }
}

/// 无底色（线框 / 透明框）的选中光晕：不画实心阴影（透明底会透出整块灰影），改为沿边框外扩几圈渐淡柔和环线，中间保持完全透明。
pub fn glow_ring(out: &mut Vec<Prim>, rect: Rect, radius: f32, s: &GlowStyle, locked: bool, doodles: &Doodles, dpr: f32, o: f32) {
    if !lit(s, locked, o) {
        return;
    }
    let color = if locked { s.faint } else { s.color };
    let (spread, bare_blur) = (s.spread * dpr, s.bare_blur * dpr);
    // 由外向内叠四圈渐浓的圆角环，内缘严格落在边框外侧，框内保持透明。
    let layers = 4u32;
    let span = spread.max(bare_blur);
    let step = span / layers as f32;
    for i in (0..layers).rev() {
        let t = (i + 1) as f32 / layers as f32;
        let pad = span * t;
        let w = step * (1.0 + t * 0.5);
        let a = o * (1.0 - t * 0.5) / layers as f32;
        let r = [rect[0] - pad, rect[1] - pad, rect[2] + pad, rect[3] + pad];
        ring(out, r, radius + pad, 1.0, color.alpha(a), w);
    }
    let outer = [rect[0] - spread, rect[1] - spread, rect[2] + spread, rect[3] + spread];
    let size = s.lock * dpr;
    if locked && size > 0.0
        && let Some(d) = doodles.get("lock")
    {
        let at = [outer[2] - size, outer[1] - size - spread];
        doodle::paint(out, d, at, size, &doodle::Ink { ink: s.color.alpha(o), paper: [0.0; 4], tint: None, width: s.lock_width * dpr });
    }
}

/// 锁住的卡右上角里的小锁（平时就画，选中时光晕那枚在卡外，两枚不同时出现：选中的锁住卡只留光晕的）。
pub fn lock_badge(out: &mut Vec<Prim>, rect: Rect, e: &EditRule, doodles: &Doodles, dpr: f32, o: f32) {
    let b = &e.lock;
    let size = b.size * dpr;
    let Some(d) = doodles.get("lock").filter(|_| size > 0.0) else { return };
    let at = [rect[2] - size - b.inset * dpr, rect[1] + b.inset * dpr];
    doodle::paint(out, d, at, size, &doodle::Ink { ink: b.color.alpha(o), paper: [0.0; 4], tint: None, width: b.width * dpr });
}

/// 界面这一帧的编辑记号（kb-app 手势给，屏幕物理像素）。选中卡自己的选中框画在卡里（node.rs，跟着卡的层次）；这里画盖在最上面的。
#[derive(Clone, Copy, Debug, Default)]
pub struct Marks {
    /// 框选框。
    pub marquee: Option<Rect>,
    /// 只选中一张能改大小的卡时：它（改大小时是预览）的外框和给哪些手柄。
    pub handles: Option<(Rect, Handles)>,
    /// 对齐细线（每轴最多一条），两头的屏幕点。
    pub guides: [Option<[Point; 2]>; 2],
    /// 改大小时的小签：指针位置和要写的 [宽, 高]（卡的尺寸单位，取整）。
    pub pill: Option<(Point, [u32; 2])>,
}

/// 画盖在白板最上面的编辑记号：对齐线、框选框、手柄、小签。
pub fn paint(out: &mut Vec<Prim>, m: &Marks, theme: &Theme, dpr: f32) {
    let e = &theme.edit;
    for [a, b] in m.guides.iter().flatten() {
        out.push(Prim::Line { points: vec![*a, *b], color: e.guide.color.0, width: e.guide.width * dpr });
    }
    if let Some(r) = m.marquee {
        out.push(Prim::Fill { rect: r, radius: 0.0, corner: 1.0, color: e.marquee_fill.0 });
        ring(out, r, 0.0, 1.0, e.marquee.color.0, e.marquee.width * dpr);
    }
    if let Some((r, set)) = m.handles {
        for h in shown(r, set, e, dpr) {
            let c = spot(r, h);
            // 角是小方块，边是顺着边的短条。
            let [w, t] = if h[0] != 0 && h[1] != 0 { [e.corner, e.corner] } else { e.side }.map(|v| v * dpr / 2.0);
            let (hw, hh) = if h[1] == 0 { (t, w) } else { (w, t) };
            let rect = [c[0] - hw, c[1] - hh, c[0] + hw, c[1] + hh];
            let rad = t.min(hw).min(hh) / 2.0;
            out.push(Prim::Fill { rect, radius: rad, corner: 1.0, color: e.fill.0 });
            ring(out, rect, rad, 1.0, e.ring.0, e.ring_width * dpr);
        }
    }
    if let Some((p, [w, h])) = m.pill {
        pill(out, p, &format!("{w} × {h}"), e, dpr);
    }
}

/// 选中的区域（展开的身子）和文件夹（收起的框）的光晕：它们的纸不经过 node.rs，由 board/cards.rs 在画纸之前调用（光晕是阴影，要垫在纸下面）。
/// radius 是屏上圆角（样式圆角 × 这块此刻的尺寸单位）；`bare` 为透明底（线框）时只画外圈环状柔光、不铺整块底影；没有选中光晕样式的主题什么也不画。
pub fn halo(out: &mut Vec<Prim>, theme: &Theme, rect: Rect, radius: f32, locked: bool, bare: bool, dpr: f32, o: f32) {
    let Some(s) = theme.state.get("selected").and_then(|p| p.glow.as_ref()) else { return };
    let mut style = GlowStyle::default();
    kb_theme::Field::apply(&mut style, s, &kb_theme::Cx { palette: None });
    let radius = radius.min((rect[2] - rect[0]) / 2.0).min((rect[3] - rect[1]) / 2.0);
    if bare {
        glow_ring(out, rect, radius, &style, locked, &theme.doodle, dpr, o);
    } else {
        glow(out, rect, radius, &style, locked, &theme.doodle, dpr, o);
    }
}

/// 墨色小签：左上角在指针右下 [edit] pill.at，字居中。
fn pill(out: &mut Vec<Prim>, p: Point, s: &str, e: &EditRule, dpr: f32) {
    let t = &e.pill;
    let [px, py] = t.pad.map(|v| v * dpr);
    let (w, h) = (measure::width(s, t.size, 0.0) * dpr + 2.0 * px, t.size * dpr + 2.0 * py);
    let at = [p[0] + t.at[0] * dpr, p[1] + t.at[1] * dpr];
    out.push(Prim::Fill { rect: [at[0], at[1], at[0] + w, at[1] + h], radius: t.radius * dpr, corner: 1.0, color: t.fill.0 });
    out.push(Prim::Text(Text {
        text: s.to_string(),
        font: t.font.clone(),
        origin: [at[0] + px, at[1] + py],
        size: t.size,
        weight: t.weight,
        line_height: 1.0,
        max_width: f32::INFINITY,
        max_lines: 1,
        align: Align::Start,
        color: t.ink.0,
        scale: dpr,
        stroke: 0.0,
        tracking: 0.0,
        spans: Vec::new(),
    }));
}
