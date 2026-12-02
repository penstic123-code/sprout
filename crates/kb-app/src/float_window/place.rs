//! 浮窗摆在哪、多大：默认尺寸、标题栏拖动与右下角改大小、目标矩形、窗口动效。只算矩形，不画。
//! 尺寸、留白、错开步长全部来自主题 `[ui.window]`；窗口矩形的补间走 `kb-motion`。

use kb_scene::draw::Rect;
use kb_theme::{Ease, Transition};
use kb_ui::{Ui, geom::contains};

use super::{
    In,
    win::{Content, FloatWin},
};

/// 这一帧所有浮窗共用的物理像素限制。
pub(super) struct Limits {
    pub d: f32,
    pub pad: f32,
    pub gap: f32,
    pub min: [f32; 2],
    pub max: [f32; 2],
    pub head_h: f32,
    pub grip: f32,
    /// 全屏窗能铺的矩形：可用区去掉底下的工具条（托盘收着时的位置）、有最小化小条时再让出右边那一列。
    pub full: Rect,
}

impl Limits {
    pub fn of(ui: &Ui, f: &In, strip: bool) -> Self {
        let d = f.dpr;
        let rule = &f.theme.ui.window;
        let pad = rule.pad * d;
        let min = [rule.min_size[0] * d, rule.min_size[1] * d];
        let max = [((f.area[2] - f.area[0]) - pad * 2.0).max(min[0]), ((f.area[3] - f.area[1]) - pad * 2.0).max(min[1])];
        let bar_top = crate::layers::toolbar(f.theme, f.area, [0.0, crate::toolbar::height(f.theme, d)], d, 0.0)[1];
        let right = if strip { rule.tray_max_w * d + pad } else { 0.0 };
        let full = [f.area[0], f.area[1], f.area[2] - right, bar_top - f.theme.ui_style("toolbar", &[]).padding * d];
        Self { d, pad, gap: rule.gap * d, min, max, head_h: ui.size("button")[1] + pad, grip: rule.grip * d, full }
    }
}

/// 默认物理尺寸 [宽, 高]：演示窗按可用区比例，读书白板靠右占阅读页右半，区域和卡按主题默认。
pub(super) fn default_size(w: &FloatWin, f: &In, lim: &Limits) -> [f32; 2] {
    let rule = &f.theme.ui.window;
    let (d, max) = (lim.d, lim.max);
    match &w.content {
        Content::Demo { .. } => [max[0] * rule.demo, max[1] * rule.demo],
        Content::Read { .. } => [
            (f.win[0] * (1.0 - f.theme.ui.read.split) - lim.pad * 2.0).max(rule.read_min_w * d).min(max[0]),
            (f.win[1] - lim.pad * 2.0).min(max[1]),
        ],
        Content::Board { .. } | Content::Locate { .. } => [(rule.default_size[0] * d).min(max[0]), (rule.default_size[1] * d).min(max[1])],
        Content::Card { .. } => [(rule.card_size[0] * d).min(max[0]), (rule.card_size[1] * d).min(max[1])],
        Content::Memo { .. } => [(rule.memo_size[0] * d).min(max[0]), (rule.memo_size[1] * d).min(max[1])],
    }
}

/// 拖标题栏移动、拖右下角改大小（全屏和飞出期间不响应；本帧不是它响应指针就放手）。
pub(super) fn drag(w: &mut FloatWin, f: &In, lim: &Limits, active: bool, picker_open: bool, def: [f32; 2]) {
    let (d, rule) = (lim.d, &f.theme.ui.window);
    if !f.input.down || !active || w.fullscreen || w.keeping {
        w.moving = None;
        w.resizing = None;
    } else if let Some((start_p, start_sz)) = w.resizing
        && let Some(p) = f.input.pointer
    {
        let nw = (start_sz[0] + (p[0] - start_p[0]) / d).clamp(rule.min_size[0], lim.max[0] / d);
        let nh = (start_sz[1] + (p[1] - start_p[1]) / d).clamp(rule.min_size[1], lim.max[1] / d);
        w.size = Some([nw, nh]);
    } else if let Some((start_p, start_pos)) = w.moving
        && let Some(p) = f.input.pointer
    {
        let cur_w = w.size.map_or(def[0], |s| (s[0] * d).clamp(lim.min[0], lim.max[0]));
        let nx = (start_pos[0] + (p[0] - start_p[0]) / d).clamp(0.0, ((f.win[0] - cur_w) / d).max(0.0));
        let ny = (start_pos[1] + (p[1] - start_p[1]) / d).clamp(0.0, ((f.win[1] - lim.head_h) / d).max(0.0));
        w.pos = Some([nx, ny]);
    } else if f.input.pressed
        && !picker_open
        && let Some(p) = f.input.pointer
    {
        if contains(w.grip_rect, p) {
            w.resizing = Some((p, w.size.unwrap_or([def[0] / d, def[1] / d])));
        } else if contains(w.head_rect, p) {
            // 点在标题栏非按钮区 → 开始拖动窗口
            w.moving = Some((p, w.pos.unwrap_or([w.panel_rect[0] / d, w.panel_rect[1] / d])));
        }
    }
}

/// 这一帧窗口该落在的物理矩形：保留飞出时缩向可用区中央，全屏铺满可用区去掉工具条和最小化小条的那块（`Limits::full`），否则按用户摆的（没摆过按默认规则）。
pub(super) fn target(w: &FloatWin, f: &In, lim: &Limits, def: [f32; 2]) -> Rect {
    let (d, pad, rule) = (lim.d, lim.pad, &f.theme.ui.window);
    if w.keeping {
        let cx = (f.area[0] + f.area[2]) * 0.5;
        let cy = (f.area[1] + f.area[3]) * 0.5;
        let half = lim.grip;
        return [cx - half, cy - half, cx + half, cy + half];
    }
    if w.fullscreen {
        return [lim.full[0] + pad, lim.full[1] + pad, lim.full[2] - pad, lim.full[3] - pad];
    }
    let [rw, rh] = match w.size {
        Some([cw, ch]) => [(cw * d).clamp(lim.min[0], lim.max[0]), (ch * d).clamp(lim.min[1], lim.max[1])],
        None => def,
    };
    let (x0, y0) = match w.pos {
        Some([px, py]) => ((px * d).clamp(0.0, (f.win[0] - rw).max(0.0)), (py * d).clamp(0.0, (f.win[1] - lim.head_h).max(0.0))),
        None if w.is_read() || w.beside => ((f.win[0] - rw - pad).max(f.area[0] + pad * 0.5), (f.win[1] - rh) * 0.5),
        None => {
            let off = if w.is_demo() { 0.0 } else { (w.slot as f32) * rule.cascade * d };
            let bx = f.area[0] + (f.area[2] - f.area[0] - rw) * 0.5 + off;
            let by = f.area[1] + (f.area[3] - f.area[1] - rh) * 0.5 + off;
            (
                bx.clamp(f.area[0] + pad * 0.5, (f.win[0] - rw - pad * 0.5).max(f.area[0])),
                by.clamp(f.area[1] + pad * 0.5, (f.win[1] - rh - pad * 0.5).max(f.area[1])),
            )
        }
    };
    [x0, y0, x0 + rw, y0 + rh]
}

/// 窗口矩形的补间结果。
pub(super) struct Shown {
    pub panel: Rect,
    /// 演示蒙层此刻的透明度（别的窗恒为 0）。
    pub veil: f32,
    /// 矩形还在动（保留飞出收尾也看它）。
    pub rect_moving: bool,
    /// 矩形或蒙层还在动画。
    pub animating: bool,
}

/// 驱动窗口矩形和演示蒙层的动效：拖动 / 缩放期间和首帧直接贴手，别的时候走主题的 panel / pop 补间。
pub(super) fn animate(w: &mut FloatWin, f: &In, target: Rect) -> Shown {
    let spec_panel = f.theme.transition("panel");
    let spec_pop = f.theme.transition("pop");
    w.rect_anim.reduced = f.reduced;
    w.veil_anim.reduced = f.reduced;
    let dragging = w.moving.is_some() || w.resizing.is_some();
    let panel = if dragging || !w.seeded {
        w.seeded = true;
        // 拖动/缩放期间直接贴手，顺便把动效轨道锚在当前值。
        w.rect_anim.drive(w.id, target, Transition { ms: 0.0, ease: Ease::Linear }, f.now)
    } else {
        w.rect_anim.drive(w.id, target, spec_panel, f.now)
    };
    let rect_moving = w.rect_anim.sweep();
    let mut animating = rect_moving;
    let veil = if w.is_demo() {
        let a = w.veil_anim.drive(w.id, if w.keeping { 0.0 } else { 1.0 }, spec_pop, f.now);
        animating |= w.veil_anim.sweep();
        a
    } else {
        0.0
    };
    Shown { panel, veil, rect_moving, animating }
}
