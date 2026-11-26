//! 白板编辑的记号（ui-redesign.md「白板编辑规矩」）：选中框、手柄、框选框、对齐细线、改大小时指针旁的"宽 × 高"小签。
//! 都是屏上粗细不变的界面线（乘 dpr，不乘缩放），数在主题 [edit] 和 [state.selected] outline。
//! 手柄的位置只在这里算一处：画（`paint`）和按（`handle_at`，kb-app 手势）用同一份。

use kb_domain::{Id, Snapshot};
use kb_theme::{Doodles, EditRule, OutlineStyle, Theme};

use crate::{
    doodle,
    draw::{Align, Color, Point, Prim, Rect, Text},
    hit::Index,
    measure,
    pencil::ring,
    sheet,
    space::SpaceView,
};

/// 一张卡给哪些手柄：全部八个（卡），只有四角（照片、视频：锁比例），只有左右两边加四角（自由文字：只改宽，高跟着字）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handles {
    All,
    Corners,
    Width,
}

/// 手柄 = 每轴 -1 起边 / 0 中间 / 1 止边。角在前（重叠时角优先），边在后。
const CORNERS: [[i8; 2]; 4] = [[-1, -1], [1, -1], [1, 1], [-1, 1]];
const SIDES: [[i8; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

impl Handles {
    /// 这一组里有没有 h。
    pub fn has(self, h: [i8; 2]) -> bool {
        match self {
            Handles::All => true,
            Handles::Corners => h[0] != 0 && h[1] != 0,
            Handles::Width => h[0] != 0,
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

/// 外框 r 上此刻露出来的手柄（角优先；边在屏上短于 side_min 就不出），按"先角后边"的顺序。
fn shown(r: Rect, set: Handles, e: &EditRule, dpr: f32) -> impl Iterator<Item = [i8; 2]> {
    let min = e.side_min * dpr;
    let long = [r[2] - r[0] >= min, r[3] - r[1] >= min];
    CORNERS.into_iter().chain(SIDES.into_iter().filter(move |h| if h[0] == 0 { long[0] } else { long[1] })).filter(move |h| set.has(*h))
}

/// 按在哪个手柄上（抓取范围是 [edit] grab 见方，角先于边）；都不在就是 None。
pub fn handle_at(r: Rect, set: Handles, p: Point, e: &EditRule, dpr: f32) -> Option<[i8; 2]> {
    let g = e.grab * dpr / 2.0;
    shown(r, set, e, dpr).find(|h| {
        let c = spot(r, *h);
        (p[0] - c[0]).abs() <= g && (p[1] - c[1]).abs() <= g
    })
}

/// 选中框：离纸边 gap、宽 width 的一圈线，圆角 = 纸的屏上圆角 + 离边，角形 corner 同纸。锁住的换淡墨、右上角外一枚小锁。
/// rect、radius 是纸的屏幕矩形和屏上圆角；o 乘在颜色上（卡淡出时跟着淡）。
#[allow(clippy::too_many_arguments)]
pub fn outline(out: &mut Vec<Prim>, rect: Rect, radius: f32, corner: f32, s: &OutlineStyle, locked: bool, doodles: &Doodles, dpr: f32, o: f32) {
    let color = if locked { s.faint.0 } else { s.color.0 };
    let (w, gap) = (s.width * dpr, s.off * dpr);
    if w <= 0.0 || color[3] * o <= 0.0 {
        return;
    }
    let off = gap + w / 2.0;
    let r = [rect[0] - off, rect[1] - off, rect[2] + off, rect[3] + off];
    ring(out, r, radius + off, corner, fade(color, o), w);
    let size = s.lock * dpr;
    if locked && size > 0.0
        && let Some(d) = doodles.get("lock")
    {
        let at = [r[2] - size, r[1] - size - gap];
        doodle::paint(out, d, at, size, &doodle::Ink { ink: fade(color, o), paper: [0.0; 4], tint: None, width: w });
    }
}

fn fade(c: Color, o: f32) -> Color {
    [c[0], c[1], c[2], c[3] * o]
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

/// 画盖在白板最上面的编辑记号：选中的区域和文件夹的选中框（它们不走 node.rs）、对齐线、框选框、手柄、小签。
pub fn paint(out: &mut Vec<Prim>, m: &Marks, selected: &std::collections::HashSet<Id>, index: &Index, snap: &Snapshot, sp: &SpaceView, theme: &Theme, dpr: f32) {
    let e = &theme.edit;
    if !selected.is_empty() {
        frames(out, selected, index, snap, sp, theme, dpr);
    }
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

/// 选中的区域（展开的身子）和文件夹（收起的纸叠）：画法不经过 node.rs，选中框在这里补。
/// 屏上圆角 = 样式圆角 × 这块此刻的尺寸单位（屏上宽 / 局部宽，和画它时的 unit 一致）。
fn frames(out: &mut Vec<Prim>, selected: &std::collections::HashSet<Id>, index: &Index, snap: &Snapshot, sp: &SpaceView, theme: &Theme, dpr: f32) {
    let Some(s) = theme.state.get("selected").and_then(|p| p.outline.as_ref()) else { return };
    let mut style = OutlineStyle::default();
    kb_theme::Field::apply(&mut style, s, &kb_theme::Cx { palette: None });
    for id in selected {
        let (Some(&k), Some(rect)) = (sp.at.get(id), index.rect(*id)) else { continue };
        let item = &sp.items[k];
        if item.frame.is_none() || item.size[0] <= 0.0 {
            continue;
        }
        let unit = (rect[2] - rect[0]) / item.size[0] as f32;
        let (r, k) = if index.is_region(*id) { (theme.frame.radius, theme.frame.corner) } else { (sp.papers[item.paper as usize].radius, sp.papers[item.paper as usize].corner) };
        let radius = (r * unit).min((rect[2] - rect[0]) / 2.0).min((rect[3] - rect[1]) / 2.0);
        let corner = sheet::corner(k, radius, rect, theme.lod.corner * dpr);
        outline(out, rect, radius, corner, &style, kb_domain::prop::flag(snap, item.node, kb_domain::prop::LOCKED), &theme.doodle, dpr, 1.0);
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
