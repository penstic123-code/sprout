//! 窗口的画布：一个 wgpu 设备、一个 surface。vello 画到中间纹理，再拷到 surface 上屏
//! （vello 要写存储纹理，surface 格式一般不支持）。来自实验 8.1。

use std::sync::Arc;

use kb_render::Renderer;
use kb_scene::DrawList;
use vello::util::{RenderContext, RenderSurface};
use winit::window::Window;

pub struct Surface {
    cx: RenderContext,
    surface: RenderSurface<'static>,
    renderer: Renderer,
}

impl Surface {
    pub fn new(window: Arc<Window>) -> Self {
        let mut cx = RenderContext { instance: kb_render::device::instance(), devices: Vec::new() };
        let size = window.inner_size();
        let surface = pollster::block_on(cx.create_surface(window, size.width.max(1), size.height.max(1), wgpu::PresentMode::AutoVsync))
            .expect("创建 surface 失败");
        let renderer = Renderer::new(&cx.devices[surface.dev_id].device);
        Self { cx, surface, renderer }
    }

    pub fn size(&self) -> [u32; 2] {
        [self.surface.config.width, self.surface.config.height]
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        // 最小化时尺寸是 0，配置 0 尺寸的 surface 会报错，跳过。
        if w > 0 && h > 0 {
            self.cx.resize_surface(&mut self.surface, w, h);
        }
    }

    /// 画一帧上屏。拿不到 surface 纹理（被遮挡、尺寸过时）就重配一次，跳过这帧。
    pub fn present(&mut self, list: &DrawList) {
        let frame = match self.surface.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => return self.cx.configure_surface(&self.surface),
        };
        let dev = &self.cx.devices[self.surface.dev_id];
        let size = self.size();
        self.renderer.render(&dev.device, &dev.queue, list, &self.surface.target_view, size);
        let view = frame.texture.create_view(&Default::default());
        let mut enc = dev.device.create_command_encoder(&Default::default());
        self.surface.blitter.copy(&dev.device, &mut enc, &self.surface.target_view, &view);
        dev.queue.submit([enc.finish()]);
        dev.queue.present(frame);
    }
}
