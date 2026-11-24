//! 图标：单位方块里的几条折线（圆头圆角），颜色跟着文字走；大小和线宽取主题 [ui.icon]。
//! 加图标只在这里加一项。

use std::f32::consts::{PI, TAU};

use kb_scene::draw::Point;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Check,
    Close,
    Plus,
    ChevronRight,
    ChevronDown,
    Reset,
    Send,
    Search,
    ChevronLeft,
    /// 往上的箭头（聊天的发送）。
    ArrowUp,
    /// 小方块（停止）。
    Stop,
    /// 三条横线各带一个旋钮（设置）。
    Settings,
    /// 钟面：圆加两根针（会话历史）。
    History,
    /// 靶心：外圈加中心一点（聚焦）。
    Focus,
}

/// 圆弧上的点，角度从 a0 走到 a1。
fn arc(c: Point, r: f32, a0: f32, a1: f32) -> Vec<Point> {
    (0..=16).map(|i| a0 + (a1 - a0) * i as f32 / 16.0).map(|a| [c[0] + r * a.cos(), c[1] + r * a.sin()]).collect()
}

impl Icon {
    /// 单位方块（0–1）里的折线。
    pub fn strokes(self) -> Vec<Vec<Point>> {
        match self {
            Icon::Check => vec![vec![[0.2, 0.52], [0.42, 0.74], [0.8, 0.28]]],
            Icon::Close => vec![vec![[0.25, 0.25], [0.75, 0.75]], vec![[0.75, 0.25], [0.25, 0.75]]],
            Icon::Plus => vec![vec![[0.5, 0.2], [0.5, 0.8]], vec![[0.2, 0.5], [0.8, 0.5]]],
            Icon::ChevronRight => vec![vec![[0.38, 0.22], [0.66, 0.5], [0.38, 0.78]]],
            Icon::ChevronDown => vec![vec![[0.22, 0.38], [0.5, 0.66], [0.78, 0.38]]],
            // 缺一口的圆圈，缺口处带箭头。
            Icon::Reset => vec![arc([0.5, 0.5], 0.32, -0.2 * PI, 1.55 * PI), vec![[0.82, 0.12], [0.82, 0.34], [0.6, 0.34]]],
            Icon::Send => vec![vec![[0.18, 0.5], [0.82, 0.5]], vec![[0.55, 0.22], [0.82, 0.5], [0.55, 0.78]]],
            Icon::Search => vec![arc([0.44, 0.44], 0.24, 0.0, TAU), vec![[0.62, 0.62], [0.82, 0.82]]],
            Icon::ChevronLeft => vec![vec![[0.62, 0.22], [0.34, 0.5], [0.62, 0.78]]],
            Icon::ArrowUp => vec![vec![[0.5, 0.82], [0.5, 0.18]], vec![[0.24, 0.44], [0.5, 0.18], [0.76, 0.44]]],
            Icon::Stop => vec![vec![[0.34, 0.34], [0.66, 0.34], [0.66, 0.66], [0.34, 0.66], [0.34, 0.34]]],
            Icon::Settings => vec![
                vec![[0.15, 0.25], [0.85, 0.25]],
                vec![[0.15, 0.5], [0.85, 0.5]],
                vec![[0.15, 0.75], [0.85, 0.75]],
                arc([0.32, 0.25], 0.08, 0.0, TAU),
                arc([0.66, 0.5], 0.08, 0.0, TAU),
                arc([0.42, 0.75], 0.08, 0.0, TAU),
            ],
            Icon::History => vec![arc([0.5, 0.5], 0.32, 0.0, TAU), vec![[0.5, 0.3], [0.5, 0.5], [0.64, 0.58]]],
            Icon::Focus => vec![arc([0.5, 0.5], 0.3, 0.0, TAU), arc([0.5, 0.5], 0.07, 0.0, TAU)],
        }
    }
}
