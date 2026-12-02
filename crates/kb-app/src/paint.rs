//! 页面的画法小件，各页都用这一份：按部件 + 色板合样式（`style`）、一块面（`sheet`）、一圈细边（`outline`）、一段字（`text`）、
//! 一行字（`text_line`，返回宽）、量宽和真实折行数（`width`、`lines`）。收集盒、目录、托盘、闪卡、我的页面都从这里取，不各抄一份。

use kb_scene::{
    draw::{Align, Prim, Rect, Text},
    sheet,
};
use kb_text::Measure as _;
use kb_theme::{NodePatch, NodeStyle, TextStyle, Theme};

use crate::measure::Measure;

/// 部件 parts 依次叠起来（后者盖前者）、再按色板 tint 取 "@solid" "@line" 之类的颜色合出来的样子。
/// 不走 `Theme::ui_style` 的通用状态：卡悬停只换高度，不垫 [ui.state.hover] 的半层纸色。
pub fn style(theme: &Theme, parts: &[&str], tint: Option<&str>) -> NodeStyle {
    let tint = NodePatch { tint: tint.map(str::to_string), ..NodePatch::default() };
    theme.resolve(parts.iter().filter_map(|p| theme.ui.parts.get(*p)).chain(std::iter::once(&tint)))
}

/// 一块面：两层影在下，面和棱在上（kb-scene sheet.rs，和白板的卡、控件同一种材质）。
pub fn sheet(out: &mut Vec<Prim>, r: Rect, s: &NodeStyle, d: f32) {
    let radius = (s.radius * d).min((r[2] - r[0]).min(r[3] - r[1]) / 2.0);
    for sh in [&s.shadow2, &s.shadow] {
        sheet::under(out, r, radius, sh, d, sh.color.0);
    }
    sheet::face(out, r, [radius, sheet::corner(s.corner, radius, r, 0.0)], s.fill, &s.bevel, &s.well, d, 1.0);
}

/// 悬停时整块往上浮 s.lift（影随高度变）：画 `sheet` 之前把矩形抬起来，里面的东西也用抬起后的矩形。
/// 只有"lift 就是浮起高度"的样式用它；闪卡的文件夹之类 lift 另有含义，不抬。
pub fn raised(r: Rect, s: &NodeStyle, d: f32) -> Rect {
    [r[0], r[1] - s.lift * d, r[2], r[3] - s.lift * d]
}

/// s（带色板的样子）换上 hot（`Ui::hit` 过渡后的样子）里的浮起高度和两层影：悬停只改"浮多高"，颜色还按色板。
pub fn lifted(s: NodeStyle, hot: &NodeStyle) -> NodeStyle {
    NodeStyle { lift: hot.lift, shadow: hot.shadow, shadow2: hot.shadow2, ..s }
}

/// 一圈细边：样式 s 的 stroke（色、宽）和圆角，走白板卡和控件共用的那支笔（kb-scene `Pen::border`，边框只有这一个入口）。
pub fn outline(out: &mut Vec<Prim>, theme: &Theme, r: Rect, s: &NodeStyle, d: f32) {
    let pen = kb_scene::pencil::Pen { pencil: &theme.pencil, color: s.stroke.color.0, width: s.stroke.width * d, dpr: d, seed: 0 };
    pen.border(out, r, s.radius * d, d, false, [0.0, 0.0]);
}

/// 一行字竖着居中在 r 里时的上沿 y（物理像素）。
pub fn mid_y(r: Rect, t: &TextStyle, d: f32) -> f32 {
    (r[1] + r[3] - t.line(d)) / 2.0
}

/// 一段字，左上角在 at，最多宽 w（物理像素）；行数取样式的 max_lines。
#[allow(clippy::too_many_arguments)]
pub fn text(out: &mut Vec<Prim>, theme: &Theme, at: [f32; 2], w: f32, s: &str, t: &TextStyle, d: f32, align: Align) {
    push(out, theme, at, w, s, t, d, align, (t.max_lines as u32).max(1));
}

/// 节点标题：同 `text`，空标题画灰的"无标题"（字和淡多少见 `Theme::shown_title`，别处不另写）。
#[allow(clippy::too_many_arguments)]
pub fn title(out: &mut Vec<Prim>, theme: &Theme, at: [f32; 2], w: f32, s: &str, t: &TextStyle, d: f32, align: Align) {
    let (s, fade) = theme.shown_title(s);
    text(out, theme, at, w, s, &TextStyle { opacity: t.opacity * fade, ..t.clone() }, d, align);
}

/// 一行字（只一行，放不下截断），左上角在 at，最多宽 w（物理像素）；返回画出来多宽（物理像素），后面的字接着排。
#[allow(clippy::too_many_arguments)]
pub fn text_line(out: &mut Vec<Prim>, theme: &Theme, m: &mut Measure, at: [f32; 2], w: f32, s: &str, t: &TextStyle, d: f32) -> f32 {
    if s.is_empty() {
        return 0.0;
    }
    push(out, theme, at, w, s, t, d, Align::Start, 1);
    (width(m, theme, s, t) * d).min(w)
}

#[allow(clippy::too_many_arguments)]
fn push(out: &mut Vec<Prim>, theme: &Theme, at: [f32; 2], w: f32, s: &str, t: &TextStyle, d: f32, align: Align, max_lines: u32) {
    if s.is_empty() {
        return;
    }
    out.push(Prim::Text(Text {
        text: s.to_string(),
        font: kb_ui::font_of(t, &theme.global.font).to_string(),
        origin: at,
        size: t.size,
        weight: t.weight,
        line_height: t.line_height,
        max_width: (w / d).max(0.0),
        max_lines,
        align,
        color: [t.color.0[0], t.color.0[1], t.color.0[2], t.color.0[3] * t.opacity],
        scale: d,
        stroke: t.stroke,
        tracking: t.tracking,
        spans: Vec::new(),
    }));
}

/// 一行字不断行的宽（逻辑像素，乘 dpr 才是屏上）。
pub fn width(m: &mut Measure, theme: &Theme, s: &str, t: &TextStyle) -> f32 {
    kb_ui::Measure::width(m, s, kb_ui::font_of(t, &theme.global.font), t.size, t.weight, t.tracking)
}

/// 一段字在宽 w（物理像素）里真排出来每行的字宽（物理像素，不超过样式的 max_lines 行，空串或 w <= 0 是空）：
/// 与 `push` 用同一套字体、字号、字重、字距和 `max_width`，中英混排按词折行不会少算行。
/// 行数（卡高）和每行的字宽（标题荧光笔条）都从这一份来，两处不会对不上。
pub fn rows(m: &mut Measure, theme: &Theme, s: &str, t: &TextStyle, w: f32, d: f32) -> Vec<f32> {
    if s.is_empty() || w <= 0.0 || d <= 0.0 {
        return Vec::new();
    }
    let style = kb_text::Style {
        text: s,
        font: kb_ui::font_of(t, &theme.global.font),
        size: t.size,
        weight: t.weight,
        line_height: t.line_height,
        tracking: t.tracking,
        max_width: (w / d).max(0.0),
        center: false,
        spans: &[],
    };
    let cap = (t.max_lines.max(1.0)) as usize;
    let mut out: Vec<f32> = m.lines(&style).rows.iter().take(cap).map(|r| (r[2] * d).min(w)).collect();
    if out.is_empty() {
        out.push(0.0);
    }
    out
}
