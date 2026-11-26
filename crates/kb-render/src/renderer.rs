//! 一个 vello 渲染器：把一帧的 DrawList 画到一张存储纹理上（Rgba8Unorm）。
//! 上屏（拷到 surface）由调用方做，所以窗口和离屏截图走同一条路。

use std::path::PathBuf;

use kb_scene::DrawList;
use vello::{AaConfig, AaSupport, RenderParams, RendererOptions, Scene, peniko::Color};

use crate::{
    encode,
    images::Images,
    source::{PixelSource, Sink},
    text::TextCache,
    tiles::Tiles,
};

pub struct Renderer {
    vello: vello::Renderer,
    scene: Scene,
    text: TextCache,
    tiles: Tiles,
    /// 位图：接上知识库（set_images）之前没有，Prim::Image 不画。
    images: Option<Images>,
}

impl Renderer {
    pub fn new(device: &wgpu::Device, extra_fonts: &[Vec<u8>]) -> Self {
        let opts = RendererOptions { antialiasing_support: AaSupport::area_only(), ..Default::default() };
        let vello = vello::Renderer::new(device, opts).expect("vello 初始化失败");
        Self { vello, scene: Scene::new(), text: TextCache::new(extra_fonts), tiles: Tiles::default(), images: None }
    }

    /// 接上知识库：Prim::Image 的 src 相对 root 读。budget 是位图缓存的字节上限。wake 在后台好一张图时调用（后台线程上），叫窗口重画。
    pub fn set_images(&mut self, root: PathBuf, budget: usize, wake: impl Fn() + Send + Sync + 'static) {
        self.images = Some(Images::new(root, budget, wake));
    }

    /// 登记一个像素来源：src 以 prefix 开头的图交给它（先 set_images）。
    pub fn add_source(&mut self, prefix: &'static str, make: impl FnOnce(Sink) -> Box<dyn PixelSource>) {
        self.images.as_mut().expect("先 set_images").add_source(prefix, make);
    }

    /// 离屏截图用：等后台把在解的图解完。有新图到了返回 true，再画一遍才看得到。
    pub fn wait_images(&mut self) -> bool {
        self.images.as_mut().is_some_and(Images::wait)
    }

    /// 换了快照时调：之前解不开的图（文件当时不在）下次画到时再试。
    pub fn retry_images(&mut self) {
        if let Some(i) = &mut self.images {
            i.retry();
        }
    }

    pub fn render(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, list: &DrawList, target: &wgpu::TextureView, size: [u32; 2]) {
        self.scene.reset();
        let mut turns = Vec::new();
        if let Some(i) = &mut self.images {
            i.begin(&mut self.scene);
        }
        for p in &list.items {
            encode::prim(&mut self.scene, &mut self.text, &mut self.tiles, self.images.as_mut(), &mut turns, p);
        }
        if let Some(i) = &mut self.images {
            i.end();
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
