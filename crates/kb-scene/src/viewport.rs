//! 视口：平移 + 缩放。世界单位 = 100% 缩放下的逻辑像素；屏幕是物理像素。

#[derive(Clone, Copy, Debug)]
pub struct Viewport {
    /// 世界原点在屏幕上的位置。
    pub pan: [f64; 2],
    /// 白板缩放（不含系统 DPI）。LOD 按它判断。
    pub zoom: f64,
    /// 系统 DPI 缩放。
    pub dpr: f64,
    /// 屏幕尺寸。
    pub size: [f64; 2],
}

impl Viewport {
    pub fn scale(&self) -> f64 {
        self.zoom * self.dpr
    }

    pub fn to_screen(&self, p: [f64; 2]) -> [f64; 2] {
        [p[0] * self.scale() + self.pan[0], p[1] * self.scale() + self.pan[1]]
    }

    pub fn to_world(&self, p: [f64; 2]) -> [f64; 2] {
        [(p[0] - self.pan[0]) / self.scale(), (p[1] - self.pan[1]) / self.scale()]
    }

    /// 以屏幕点为中心缩放：那一点下的世界坐标缩放前后不动。
    pub fn zoom_at(&mut self, at: [f64; 2], factor: f64, range: [f64; 2]) {
        let s = self.scale();
        let world = [(at[0] - self.pan[0]) / s, (at[1] - self.pan[1]) / s];
        self.zoom = (self.zoom * factor).clamp(range[0], range[1]);
        let s = self.scale();
        self.pan = [at[0] - world[0] * s, at[1] - world[1] * s];
    }

    /// 让世界点 p 出现在屏幕中央。
    pub fn center_on(&mut self, p: [f64; 2]) {
        let s = self.scale();
        self.pan = [self.size[0] / 2.0 - p[0] * s, self.size[1] / 2.0 - p[1] * s];
    }
}
