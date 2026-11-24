//! 用 vello + parley 画一块样张（走的是正式程序的同一个 combo::text::draw）。

use combo::{readback, text::{self, Text}};
use vello::{AaConfig, RenderParams, Renderer, Scene, kurbo::Affine, peniko::Color};

use crate::{image::Img, samples};

pub const LABEL_H: f32 = 24.0;

pub struct VelloBlock {
    renderer: Renderer,
    text: Text,
}

impl VelloBlock {
    pub fn new(device: &wgpu::Device) -> Self {
        let opts = vello::RendererOptions { antialiasing_support: vello::AaSupport::area_only(), ..Default::default() };
        Self { renderer: Renderer::new(device, opts).expect("vello 初始化失败"), text: Text::default() }
    }

    /// scale = 系统缩放 × 白板缩放。排版用逻辑字号，再整体缩放（和白板一样）。
    pub fn render(&mut self, dev: &wgpu::Device, q: &wgpu::Queue, label: &str, scale: f32, hint: bool) -> Img {
        let (w, h) = (
            (samples::BLOCK_W * scale).ceil() as u32,
            ((samples::block_h() + LABEL_H) * scale).ceil() as u32,
        );
        let mut scene = Scene::new();
        let s = Affine::scale(scale as f64);
        let lab = self.text.layout(label, 12.0, 600.0, None);
        text::draw(&mut scene, &lab, s * Affine::translate((samples::PAD as f64, 6.0)), Color::from_rgb8(0x3b, 0x6c, 0xf6), hint);
        for (size, line, y) in samples::rows() {
            let l = self.text.layout(line, size, 400.0, None);
            let at = s * Affine::translate((samples::PAD as f64, (y + LABEL_H) as f64));
            text::draw(&mut scene, &l, at, Color::from_rgb8(0x1b, 0x1b, 0x1f), hint);
        }
        let tex = readback::target(dev, w, h, wgpu::TextureFormat::Rgba8Unorm);
        let params = RenderParams { base_color: Color::WHITE, width: w, height: h, antialiasing_method: AaConfig::Area };
        self.renderer
            .render_to_texture(dev, q, &scene, &tex.create_view(&Default::default()), &params)
            .expect("vello 渲染失败");
        Img { w, h, px: readback::read(dev, q, &tex) }
    }
}
