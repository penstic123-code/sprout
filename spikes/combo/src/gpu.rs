//! GPU：一个 wgpu 设备。vello 先画到中间纹理，拷到目标上，egui 再叠一层。
//! 这就是方案 5.4 的管线：一个设备、一个 vello 渲染器，egui 只占最上面一层。

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use vello::util::{RenderContext, RenderSurface};
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, Scene, peniko::Color};
use winit::window::Window;

/// egui 这一帧要画的东西（已经三角化）。
pub struct EguiFrame {
    pub prims: Vec<egui::ClippedPrimitive>,
    pub textures: egui::TexturesDelta,
    pub ppp: f32,
}

pub struct Gpu {
    cx: RenderContext,
    surface: RenderSurface<'static>,
    vello: Renderer,
    egui: egui_wgpu::Renderer,
    /// wgpu 校验层报出的错误数（实验 8.1 的通过条件之一）。
    pub errors: Arc<AtomicUsize>,
}

/// 只开一个后端：默认 DX12（方案第 1 节），设 WGPU_BACKEND=vulkan 可换。
/// 不用 wgpu 的"全部后端"默认值：那会顺带初始化 OpenGL，在这台 AMD 核显上会直接崩溃。
fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        display: None,
        backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::DX12),
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        memory_budget_thresholds: Default::default(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
    })
}

pub const PAPER: Color = Color::from_rgb8(0xf7, 0xf6, 0xf3);

impl Gpu {
    pub fn new(window: Arc<Window>, vsync: bool) -> Self {
        let mut cx = RenderContext { instance: instance(), devices: Vec::new() };
        let size = window.inner_size();
        let mode = if vsync {
            wgpu::PresentMode::AutoVsync
        } else {
            wgpu::PresentMode::AutoNoVsync
        };
        let surface = pollster::block_on(cx.create_surface(
            window,
            size.width.max(1),
            size.height.max(1),
            mode,
        ))
        .expect("创建 surface 失败");
        let dev = &cx.devices[surface.dev_id];
        let errors = Arc::new(AtomicUsize::new(0));
        let counter = errors.clone();
        dev.device.on_uncaptured_error(Arc::new(move |e| {
            counter.fetch_add(1, Ordering::Relaxed);
            eprintln!("wgpu 错误: {e}");
        }));
        let vello = Renderer::new(
            &dev.device,
            RendererOptions {
                antialiasing_support: AaSupport::area_only(),
                ..Default::default()
            },
        )
        .expect("vello 初始化失败");
        let egui = egui_wgpu::Renderer::new(&dev.device, surface.format, Default::default());
        Self { cx, surface, vello, egui, errors }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.cx.devices[self.surface.dev_id].device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.cx.devices[self.surface.dev_id].queue
    }

    pub fn adapter_info(&self) -> wgpu::AdapterInfo {
        self.cx.devices[self.surface.dev_id].adapter().get_info()
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.surface.format
    }

    pub fn size(&self) -> (u32, u32) {
        (self.surface.config.width, self.surface.config.height)
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        // 最小化时尺寸是 0，配置 0 尺寸的 surface 会报错，直接跳过。
        if w > 0 && h > 0 {
            self.cx.resize_surface(&mut self.surface, w, h);
        }
    }

    /// 画一帧到屏幕。拿不到 surface 纹理（被遮挡、尺寸过时）就重配一次跳过这帧。
    pub fn present(&mut self, scene: &Scene, mut egui: EguiFrame) {
        let frame = match self.surface.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => {
                // 跳过这帧也要把 egui 的纹理更新用掉，否则字形图集会缺块。
                self.upload(&mut egui.textures);
                self.cx.configure_surface(&self.surface);
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        self.draw(scene, egui, &view);
        self.queue().present(frame);
    }

    /// 画到任意同格式的目标（屏幕或离屏截图纹理）。
    pub fn draw(&mut self, scene: &Scene, mut egui: EguiFrame, target: &wgpu::TextureView) {
        self.upload(&mut egui.textures);
        let (w, h) = self.size();
        let dev = &self.cx.devices[self.surface.dev_id];
        let (device, queue) = (&dev.device, &dev.queue);
        let params = RenderParams {
            base_color: PAPER,
            width: w,
            height: h,
            antialiasing_method: AaConfig::Area,
        };
        self.vello
            .render_to_texture(device, queue, scene, &self.surface.target_view, &params)
            .expect("vello 渲染失败");

        let screen = egui_wgpu::ScreenDescriptor { size_in_pixels: [w, h], pixels_per_point: egui.ppp };
        let mut enc = device.create_command_encoder(&Default::default());
        self.surface.blitter.copy(device, &mut enc, &self.surface.target_view, target);
        let extra = self.egui.update_buffers(device, queue, &mut enc, &egui.prims, &screen);
        {
            let pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    // Load：保留 vello 画好的内容，egui 只叠在上面。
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
    }

    /// 应用 egui 的纹理增量并清空它（egui 要求每个增量都被处理）。
    /// 释放可以立刻做：本帧的图元不再引用被释放的纹理，GPU 上在用的资源由 wgpu 保活。
    fn upload(&mut self, delta: &mut egui::TexturesDelta) {
        let dev = &self.cx.devices[self.surface.dev_id];
        for (id, deltas) in delta.set.drain() {
            for d in &deltas {
                self.egui.update_texture(&dev.device, &dev.queue, id, d);
            }
        }
        for id in delta.free.drain() {
            self.egui.free_texture(&id);
        }
    }
}
