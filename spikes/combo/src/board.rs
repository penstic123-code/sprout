//! 白板：5000 张圆角卡片，每张带中英文标题和正文（8.1 的压力测试内容）。
//! 文字只排版一次（同一段文字共用一个 Layout），每帧只换 transform，和真实程序一样。

use parley::Layout;
use vello::{
    Scene,
    kurbo::{Affine, Rect, RoundedRect, Stroke},
    peniko::{Color, Fill},
};

use crate::{camera::Camera, text::{self, Text}};

pub const CARDS: usize = 5000;
const COLS: usize = 100;
pub const CARD_W: f64 = 180.0;
pub const CARD_H: f64 = 110.0;
const GAP: f64 = 28.0;
const PAD: f64 = 12.0;

const TITLES: &[&str] = &[
    "每日整理", "Weekly review", "读书笔记：思考，快与慢", "Rust 渲染管线",
    "项目 Knowledge Engine", "会议纪要 11/24", "灵感 Inspiration", "待办：发版前检查",
    "语义缩放 Semantic zoom", "中文输入法测试", "Graph layout 草稿", "旅行计划·京都",
];
const BODY: &str = "左边聊天，右边白板。缩小是点，放大原地变成卡片。Markdown is the single source of truth.";

const INK: Color = Color::from_rgb8(0x1b, 0x1b, 0x1f);
const CARD: Color = Color::from_rgb8(0xff, 0xff, 0xff);
const EDGE: Color = Color::from_rgba8(0x1b, 0x1b, 0x1f, 0x22);

pub struct Board {
    titles: Vec<Layout<()>>,
    body: Layout<()>,
}

impl Board {
    pub fn new(text: &mut Text) -> Self {
        let titles = TITLES.iter().map(|t| text.layout(t, 15.0, 600.0, Some((CARD_W - 2.0 * PAD) as f32))).collect();
        let body = text.layout(BODY, 13.0, 400.0, Some((CARD_W - 2.0 * PAD) as f32));
        Self { titles, body }
    }

    /// 第 i 张卡片在世界坐标里的位置。
    pub fn card_rect(i: usize) -> Rect {
        let (c, r) = ((i % COLS) as f64, (i / COLS) as f64);
        Rect::from_origin_size((c * (CARD_W + GAP), r * (CARD_H + GAP)), (CARD_W, CARD_H))
    }

    pub fn paint(&self, scene: &mut Scene, cam: &Camera, w: f64, h: f64) {
        let t = cam.transform();
        let s = cam.scale();
        let view = cam.visible(w, h);
        // 字太小就不画（语义缩放的雏形），否则缩到最小时 5000 段字都糊成灰。
        let show_title = s * 15.0 >= 6.0;
        let show_body = s * 13.0 >= 8.0;
        // 只有整数倍、不在动画中才适合 hinting；这里一律关，8.3 单独比较。
        for i in 0..CARDS {
            let r = Self::card_rect(i);
            if !r.overlaps(view) {
                continue;
            }
            let rr = RoundedRect::from_rect(r, 10.0);
            scene.fill(Fill::NonZero, t, CARD, None, &rr);
            scene.stroke(&Stroke::new(1.0), t, EDGE, None, &rr);
            if show_title {
                let at = t * Affine::translate((r.x0 + PAD, r.y0 + PAD));
                text::draw(scene, &self.titles[i % self.titles.len()], at, INK, false);
            }
            if show_body {
                // 正文接在标题下面（标题可能折成两行）；超出卡片的部分裁掉。
                let title_h = self.titles[i % self.titles.len()].height() as f64;
                let at = t * Affine::translate((r.x0 + PAD, r.y0 + PAD + title_h + 6.0));
                scene.push_clip_layer(Fill::NonZero, t, &rr);
                text::draw(scene, &self.body, at, INK.with_alpha(0.7), false);
                scene.pop_layer();
            }
        }
    }
}
