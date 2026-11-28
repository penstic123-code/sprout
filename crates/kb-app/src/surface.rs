//! 窗口的画布：一个 wgpu 设备、一个 surface。vello 画到中间纹理，再拷到 surface 上屏
//! （vello 要写存储纹理，surface 格式一般不支持）。egui 的输入框最后叠在最上面。来自实验 8.1。

use std::{path::PathBuf, sync::Arc};

use kb_render::Renderer;
use kb_scene::DrawList;
use vello::util::{RenderContext, RenderSurface};
use winit::window::Window;

use crate::{books::Books, egui_layer::EguiFrame};

pub struct Surface {
    cx: RenderContext,
    surface: RenderSurface<'static>,
    renderer: Renderer,
    egui: egui_wgpu::Renderer,
    /// 卡片指向的文件相对的知识库文件夹（假数据时没有）：录音的探测、播放也按它找文件（media_probe.rs、player.rs）。
    pub root: Option<PathBuf>,
}

impl Surface {
    /// images：卡片上位图相对的知识库文件夹；假数据时没有，图位只有占位。
    pub fn new(window: Arc<Window>, images: Option<PathBuf>, books: &mut Books) -> Self {
        let mut cx = RenderContext { instance: kb_render::device::instance(), devices: Vec::new() };
        crate::image_pick::set_host(window.clone());
        let size = window.inner_size();
        let surface = pollster::block_on(cx.create_surface(window.clone(), size.width.max(1), size.height.max(1), wgpu::PresentMode::AutoVsync))
            .expect("创建 surface 失败");
        let mut renderer = Renderer::new(&cx.devices[surface.dev_id].device);
        if let Some(root) = images.clone() {
            // 后台解好一张图就叫窗口重画一帧换上（winit 的 request_redraw 可以在别的线程上调）。
            let budget = crate::settings::RenderSettings::load(Some(&root)).image_cache_bytes();
            renderer.set_images(root, budget, move || window.request_redraw());
            renderer.add_source("page:", books.source());
        }
        let egui = egui_wgpu::Renderer::new(&cx.devices[surface.dev_id].device, surface.format, Default::default());
        Self { cx, surface, renderer, egui, root: images }
    }

    /// 换了快照：之前解不开的图下次画到时再试（笔记里可能刚放进那张图）。
    pub fn retry_images(&mut self) {
        self.renderer.retry_images();
    }

    /// 渲染器解不开的图（交给白板 `Board::set_missing`）。
    pub fn missing_images(&self) -> std::sync::Arc<std::collections::HashSet<std::sync::Arc<str>>> {
        self.renderer.missing_images()
    }

    pub fn size(&self) -> [u32; 2] {
        [self.surface.config.width, self.surface.config.height]
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        // 0 尺寸（最小化）由 window.rs 挡在外面，这里只收真尺寸。
        // 还原时系统会再发一次原尺寸：尺寸没变就不重建交换链和中间纹理（重建后有的驱动取下一帧要等很久）。
        if self.size() == [w, h] {
            return;
        }
        self.cx.resize_surface(&mut self.surface, w, h);
    }

    /// 画一帧上屏。返回是否真的呈上屏幕；拿不到 surface 纹理（被遮挡、尺寸过时）就重配一次并返回 false，
    /// 由调用方再要一帧（egui 的纹理更新照样用掉，否则字形图集缺块）。
    pub fn present(&mut self, list: &DrawList, mut egui: EguiFrame) -> bool {
        let frame = match self.surface.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => {
                self.upload(&mut egui);
                self.cx.configure_surface(&self.surface);
                return false;
            }
        };
        self.upload(&mut egui);
        let dev = &self.cx.devices[self.surface.dev_id];
        let (device, queue) = (&dev.device, &dev.queue);
        let size = self.size();
        self.renderer.render(device, queue, list, &self.surface.target_view, size);
        let view = frame.texture.create_view(&Default::default());
        let mut enc = device.create_command_encoder(&Default::default());
        self.surface.blitter.copy(device, &mut enc, &self.surface.target_view, &view);
        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: size, pixels_per_point: egui.ppp };
        let extra = self.egui.update_buffers(device, queue, &mut enc, &egui.prims, &screen);
        {
            let pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    // Load：保留白板画好的内容，egui 只叠在上面。
                    ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            self.egui.render(&mut pass.forget_lifetime(), &egui.prims, &screen);
        }
        queue.submit(extra.into_iter().chain([enc.finish()]));
        queue.present(frame);
        true
    }

    /// 应用 egui 的纹理增量并清空（egui 要求每个增量都被处理）。
    /// 释放可以立刻做：本帧的图元不再引用被释放的纹理，GPU 上在用的资源由 wgpu 保活。
    fn upload(&mut self, egui: &mut EguiFrame) {
        let dev = &self.cx.devices[self.surface.dev_id];
        for (id, deltas) in egui.textures.set.drain() {
            for d in &deltas {
                self.egui.update_texture(&dev.device, &dev.queue, id, d);
            }
        }
        for id in egui.textures.free.drain() {
            self.egui.free_texture(&id);
        }
    }
}
