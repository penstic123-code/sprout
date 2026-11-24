//! 自绘侧栏（方案第 1 节决定 2）：面板、气泡、输入槽、发送按钮全由 vello 画。
//! egui 只负责输入槽里的那个文字框，本文件只给出它该放在哪。

use parley::Layout;
use vello::{
    Scene,
    kurbo::{Affine, Circle, Line, Point, Rect, RoundedRect, Stroke},
    peniko::{Color, Fill, Gradient},
};

use crate::text::{self, Text};

/// 侧栏宽度（逻辑像素，对应主题 [ui.chat] width）。
pub const WIDTH: f64 = 380.0;
const PAD: f64 = 16.0;
const INPUT_H: f64 = 96.0;
const BUBBLE_R: f64 = 12.0;

const INK: Color = Color::from_rgb8(0x1b, 0x1b, 0x1f);
const ACCENT: Color = Color::from_rgb8(0x3b, 0x6c, 0xf6);
const MESSAGES: &[(bool, &str)] = &[
    (true, "把这周的读书笔记整理成一张卡片。"),
    (false, "好的，已经在白板右上角新建了「读书笔记·本周」，并连到了 3 张相关卡片。"),
    (true, "Show me everything about the render pipeline."),
];

/// 这一帧侧栏的交互状态（由 app 根据鼠标和 egui 焦点算出）。
#[derive(Default, Clone, Copy)]
pub struct State {
    pub input_focused: bool,
    pub send_hover: bool,
}

pub struct Sidebar {
    title: Layout<()>,
    bubbles: Vec<(bool, Layout<()>)>,
}

/// 侧栏各部分的位置（逻辑像素），app 用来放 egui 输入框、判断悬停。
pub struct Rects {
    pub well: Rect,
    pub input: Rect,
    pub send: Circle,
}

pub fn rects(h: f64) -> Rects {
    let well = Rect::new(PAD, h - PAD - INPUT_H, WIDTH - PAD, h - PAD);
    Rects {
        well,
        input: Rect::new(well.x0 + 12.0, well.y0 + 10.0, well.x1 - 52.0, well.y1 - 10.0),
        send: Circle::new((well.x1 - 26.0, well.y1 - 26.0), 16.0),
    }
}

impl Sidebar {
    pub fn new(text: &mut Text) -> Self {
        let max = (WIDTH * 0.72) as f32;
        Self {
            title: text.layout("对话", 15.0, 600.0, None),
            bubbles: MESSAGES.iter().map(|(me, s)| (*me, text.layout(s, 13.0, 400.0, Some(max)))).collect(),
        }
    }

    /// h 是窗口逻辑高度；dpr 把逻辑像素换成物理像素。
    pub fn paint(&self, scene: &mut Scene, h: f64, dpr: f64, st: State) {
        let t = Affine::scale(dpr);
        // 面板：半透明渐变，右侧一条细线。
        let panel = Rect::new(0.0, 0.0, WIDTH, h);
        let fill = Gradient::new_linear((0.0, 0.0), (0.0, h))
            .with_stops([Color::from_rgba8(255, 255, 255, 0xf8), Color::from_rgba8(0xf7, 0xf6, 0xf3, 0xf8)]);
        scene.fill(Fill::NonZero, t, &fill, None, &panel);
        scene.stroke(&Stroke::new(1.0), t, INK.with_alpha(0.08), None, &Line::new((WIDTH, 0.0), (WIDTH, h)));
        text::draw(scene, &self.title, t * Affine::translate((PAD + 4.0, PAD)), INK, false);

        // 气泡：自己的靠右、强调色；AI 的靠左、白底。
        let mut y = 56.0;
        for (me, l) in &self.bubbles {
            let (bw, bh) = (l.width() as f64 + 24.0, l.height() as f64 + 16.0);
            let x = if *me { WIDTH - PAD - bw } else { PAD };
            let r = RoundedRect::new(x, y, x + bw, y + bh, BUBBLE_R);
            let (bg, fg) = if *me { (ACCENT, Color::WHITE) } else { (Color::WHITE, INK) };
            scene.fill(Fill::NonZero, t, bg, None, &r);
            text::draw(scene, l, t * Affine::translate((x + 12.0, y + 8.0)), fg, false);
            y += bh + 12.0;
        }

        // 输入槽：白底 + 柔和阴影；获得焦点时加强调色描边（主题 [state.focus]）。
        let rs = rects(h);
        let well = RoundedRect::from_rect(rs.well, 12.0);
        scene.draw_blurred_rounded_rect(t * Affine::translate((0.0, 4.0)), well.rect(), INK.with_alpha(0.10), 12.0, 10.0);
        scene.fill(Fill::NonZero, t, Color::WHITE, None, &well);
        if st.input_focused {
            scene.stroke(&Stroke::new(1.5), t, ACCENT, None, &well);
        }

        // 发送按钮：悬停时变深（主题 [state.hover]）。
        let c = rs.send;
        let bg = if st.send_hover { Color::from_rgb8(0x2a, 0x55, 0xd8) } else { ACCENT };
        scene.fill(Fill::NonZero, t, bg, None, &c);
        let arrow = Stroke::new(2.0).with_caps(vello::kurbo::Cap::Round);
        let (cx, cy) = (c.center.x, c.center.y);
        scene.stroke(&arrow, t, Color::WHITE, None, &Line::new((cx, cy + 6.0), (cx, cy - 6.0)));
        scene.stroke(&arrow, t, Color::WHITE, None, &Line::new((cx - 5.0, cy - 1.0), Point::new(cx, cy - 6.0)));
        scene.stroke(&arrow, t, Color::WHITE, None, &Line::new((cx + 5.0, cy - 1.0), Point::new(cx, cy - 6.0)));
    }
}
