//! 用 glyphon（cosmic-text + swash 光栅化成位图）画同样的样张，作为退路方案的对照。

use glyphon::{
    Attrs, Buffer, Cache, Color, Family, FontSystem, Metrics, Resolution, Shaping, SwashCache, TextArea,
    TextAtlas, TextBounds, TextRenderer, Viewport,
};
use combo::readback;

use crate::{image::Img, samples, vello_block::LABEL_H};

const FMT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const FONT: &str = "Microsoft YaHei UI";

pub struct GlyphonBlock {
    fonts: FontSystem,
    swash: SwashCache,
    cache: Cache,
}

impl GlyphonBlock {
    pub fn new(device: &wgpu::Device) -> Self {
        Self { fonts: FontSystem::new(), swash: SwashCache::new(), cache: Cache::new(device) }
    }

    fn buffer(&mut self, s: &str, px: f32) -> Buffer {
        let mut b = Buffer::new(&mut self.fonts, Metrics::new(px, px * 1.5));
        b.set_text(s, &Attrs::new().family(Family::Name(FONT)), Shaping::Advanced, None);
        b.shape_until_scroll(&mut self.fonts, false);
        b
    }

    pub fn render(&mut self, dev: &wgpu::Device, q: &wgpu::Queue, label: &str, scale: f32) -> Img {
        let (w, h) = (
            (samples::BLOCK_W * scale).ceil() as u32,
            ((samples::block_h() + LABEL_H) * scale).ceil() as u32,
        );
        // glyphon 直接按物理像素字号光栅化（这正是它在整数位置上清晰的原因）。
        let mut items = vec![(self.buffer(label, 12.0 * scale), 6.0 * scale, Color::rgb(0x3b, 0x6c, 0xf6))];
        for (size, line, y) in samples::rows() {
            items.push((self.buffer(line, size * scale), (y + LABEL_H) * scale, Color::rgb(0x1b, 0x1b, 0x1f)));
        }
        let mut viewport = Viewport::new(dev, &self.cache);
        viewport.update(q, Resolution { width: w, height: h });
        let mut atlas = TextAtlas::new(dev, q, &self.cache, FMT);
        let mut renderer = TextRenderer::new(&mut atlas, dev, Default::default(), None);
        let bounds = TextBounds { left: 0, top: 0, right: w as i32, bottom: h as i32 };
        let areas = items.iter().map(|(b, top, c)| TextArea {
            buffer: b,
            left: samples::PAD * scale,
            top: *top,
            scale: 1.0,
            bounds,
            default_color: *c,
            custom_glyphs: &[],
        });
        renderer.prepare(dev, q, &mut self.fonts, &mut atlas, &viewport, areas, &mut self.swash).expect("glyphon 准备失败");

        let tex = readback::target(dev, w, h, FMT);
        let view = tex.create_view(&Default::default());
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glyphon"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            renderer.render(&atlas, &viewport, &mut pass).expect("glyphon 渲染失败");
        }
        q.submit([enc.finish()]);
        Img { w, h, px: readback::read(dev, q, &tex) }
    }
}
