//! 一个 vello 渲染器：把一帧的 DrawList 画到一张存储纹理上（Rgba8Unorm）。
//! 上屏（拷到 surface）由调用方做，所以窗口和离屏截图走同一条路。

use kb_scene::DrawList;
use vello::{AaConfig, AaSupport, RenderParams, RendererOptions, Scene, peniko::Color};

use crate::{encode, text::TextCache, tiles::Tiles};

pub struct Renderer {
    vello: vello::Renderer,
    scene: Scene,
    text: TextCache,
    tiles: Tiles,
}

impl Renderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let opts = RendererOptions { antialiasing_support: AaSupport::area_only(), ..Default::default() };
        let vello = vello::Renderer::new(device, opts).expect("vello 初始化失败");
        Self { vello, scene: Scene::new(), text: TextCache::default(), tiles: Tiles::default() }
    }

    pub fn render(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, list: &DrawList, target: &wgpu::TextureView, size: [u32; 2]) {
        self.scene.reset();
        let mut turns = Vec::new();
        for p in &list.items {
            encode::prim(&mut self.scene, &mut self.text, &mut self.tiles, &mut turns, p);
        }
        self.text.sweep();
        self.tiles.sweep();
        let params = RenderParams {
            base_color: Color::new(list.background),
            width: size[0],
            height: size[1],
            antialiasing_method: AaConfig::Area,
        };
        self.vello.render_to_texture(device, queue, &self.scene, target, &params).expect("vello 渲染失败");
    }
}
