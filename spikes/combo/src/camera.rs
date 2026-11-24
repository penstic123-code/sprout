//! 白板视口：平移 + 缩放。坐标约定：世界单位 = 100% 缩放下的逻辑像素。

use vello::kurbo::{Affine, Point, Rect, Vec2};

#[derive(Clone, Copy)]
pub struct Camera {
    /// 世界原点在屏幕上的位置（物理像素）。
    pub pan: Vec2,
    /// 白板缩放（不含系统 DPI）。
    pub zoom: f64,
    /// 系统 DPI 缩放（1.0 / 1.25 / 1.5 / 2.0 ……）。
    pub dpr: f64,
}

impl Camera {
    pub fn scale(&self) -> f64 {
        self.zoom * self.dpr
    }

    /// 世界 → 屏幕物理像素。
    pub fn transform(&self) -> Affine {
        Affine::translate(self.pan) * Affine::scale(self.scale())
    }

    pub fn to_screen(&self, r: Rect) -> Rect {
        self.transform().transform_rect_bbox(r)
    }

    /// 屏幕上可见的世界范围，用来跳过画面外的卡片。
    pub fn visible(&self, w: f64, h: f64) -> Rect {
        self.transform().inverse().transform_rect_bbox(Rect::new(0.0, 0.0, w, h))
    }

    /// 以鼠标为中心缩放：鼠标下的世界点缩放前后不动。
    pub fn zoom_at(&mut self, at: Point, factor: f64) {
        let world = (at.to_vec2() - self.pan) / self.scale();
        self.zoom = (self.zoom * factor).clamp(0.05, 8.0);
        self.pan = at.to_vec2() - world * self.scale();
    }
}
