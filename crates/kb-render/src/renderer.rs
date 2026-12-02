//! 一个 vello 渲染器：把一帧的 DrawList 画到一张存储纹理上（Rgba8Unorm）。
//! 上屏（拷到 surface）由调用方做，所以窗口和离屏截图走同一条路。

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use kb_scene::{DrawList, draw::Prim};
use vello::{AaConfig, AaSupport, RenderParams, RendererOptions, Scene, peniko::Color};

/// vello 0.12 内部 `bin_data` 固定容量为 `1 << 18 = 262_144` u32，若 `layout.bin_data_start` 越过该上限会直接下溢 panic（linebender/vello#788）。
/// 单批编码逼近该上限时，渲染器在顶层自动拆成多批并合成到同一张目标纹理，避免极端大场景漏画或闪退。
const MAX_DRAW_INFO_WORDS: u32 = 200_000;

const COMPOSITE_WGSL: &str = r#"
@group(0) @binding(0) var dst_tex: texture_2d<f32>;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var out_tex: texture_storage_2d<rgba8unorm, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let dim = textureDimensions(out_tex);
    if id.x >= dim.x || id.y >= dim.y {
        return;
    }
    let p = vec2<i32>(id.xy);
    let d = textureLoad(dst_tex, p, 0);
    let s = textureLoad(src_tex, p, 0);
    let out_a = s.a + d.a * (1.0 - s.a);
    let out_rgb = select(vec3<f32>(0.0), (s.rgb * s.a + d.rgb * d.a * (1.0 - s.a)) / out_a, out_a > 1e-6);
    textureStore(out_tex, p, vec4<f32>(out_rgb, out_a));
}
"#;

/// 多批合成器：仅当单帧超限时懒加载，把后一批的透明背景结果按标准直通 alpha 叠在前一批结果上。
struct Compositor {
    pipeline: wgpu::ComputePipeline,
    bgl: wgpu::BindGroupLayout,
    size: [u32; 2],
    a: (wgpu::Texture, wgpu::TextureView),
    b: (wgpu::Texture, wgpu::TextureView),
    c: (wgpu::Texture, wgpu::TextureView),
}

impl Compositor {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kb_multipass_composite"),
            source: wgpu::ShaderSource::Wgsl(COMPOSITE_WGSL.into()),
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("kb_multipass_composite"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let bgl = pipeline.get_bind_group_layout(0);
        let a = Self::make_tex(device, size);
        let b = Self::make_tex(device, size);
        let c = Self::make_tex(device, size);
        Self { pipeline, bgl, size, a, b, c }
    }

    fn make_tex(device: &wgpu::Device, size: [u32; 2]) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("kb_multipass_scratch"),
            size: wgpu::Extent3d { width: size[0].max(1), height: size[1].max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        (tex, view)
    }

    fn ensure(&mut self, device: &wgpu::Device, size: [u32; 2]) {
        if self.size != size {
            self.size = size;
            self.a = Self::make_tex(device, size);
            self.b = Self::make_tex(device, size);
            self.c = Self::make_tex(device, size);
        }
    }

    fn blend(&self, device: &wgpu::Device, queue: &wgpu::Queue, dst: &wgpu::TextureView, src: &wgpu::TextureView, out: &wgpu::TextureView, size: [u32; 2]) {
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(dst) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(src) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(out) },
            ],
        });
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.dispatch_workgroups(size[0].div_ceil(8), size[1].div_ceil(8), 1);
        }
        queue.submit([enc.finish()]);
    }
}

use crate::{
    encode,
    images::Images,
    source::{PixelSource, Sink},
    text::TextCache,
    tiles::Tiles,
};

/// 上一次 `render` 里编码之外的部分（bench 报）。
#[derive(Default, Clone, Copy)]
pub struct Split {
    /// 花在 vello `render_to_texture`（CPU 侧准备和提交）上的时间；其余是图元编码。
    pub vello: std::time::Duration,
    pub passes: usize,
    /// 超过 vello 缓冲上限、整层跳过的图元数。
    pub dropped: u32,
}

pub struct Renderer {
    split: Split,
    vello: vello::Renderer,
    scene: Scene,
    text: TextCache,
    tiles: Tiles,
    batch: encode::Batch,
    scratch: encode::Scratch,
    turns: Vec<vello::kurbo::Affine>,
    /// 位图：接上知识库（set_images）之前没有，Prim::Image 不画。
    images: Option<Images>,
    /// 极端大场景多批合成器（普通帧始终为 None，零显存占用）。
    compositor: Option<Compositor>,
}

impl Renderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let opts = RendererOptions { antialiasing_support: AaSupport::area_only(), ..Default::default() };
        let vello = vello::Renderer::new(device, opts).expect("vello 初始化失败");
        Self { split: Split::default(), vello, scene: Scene::new(), text: TextCache::default(), tiles: Tiles::default(), batch: encode::Batch::default(), scratch: encode::Scratch::default(), turns: Vec::new(), images: None, compositor: None }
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

    /// 解不开的图（文件不在、坏图）的 src：交给白板（kb-scene `Board::set_missing`），照片卡改画占位或退回不带图的样子。
    /// 同一份一直交出去，变了才换一份（按指针比）。还没接上知识库是空的。
    pub fn missing_images(&self) -> Arc<HashSet<Arc<str>>> {
        self.images.as_ref().map(Images::missing).unwrap_or_default()
    }

    /// 换了快照时调：之前解不开的图（文件当时不在）下次画到时再试。
    pub fn retry_images(&mut self) {
        if let Some(i) = &mut self.images {
            i.retry();
        }
    }

    pub fn render(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, list: &DrawList, target: &wgpu::TextureView, size: [u32; 2]) {
        self.render_with_cap(device, queue, list, target, size, MAX_DRAW_INFO_WORDS);
    }

    pub fn split(&self) -> Split {
        self.split
    }

    fn render_with_cap(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, list: &DrawList, target: &wgpu::TextureView, size: [u32; 2], cap: u32) -> usize {
        self.scene.reset();
        self.turns.clear();
        self.text.begin(size);
        self.text.prepare(list.items.iter().filter_map(|p| match p {
            Prim::Text(t) => Some(t),
            _ => None,
        }));
        let view = [0.0, 0.0, size[0] as f32, size[1] as f32];
        if let Some(i) = &mut self.images {
            i.begin(&mut self.scene);
        }
        let bg = Color::new(list.background);
        let mut used_words: u32 = 4; // 预留 keep_atlas 占位
        let mut skipped_clips: Vec<bool> = Vec::new();
        let mut passes: usize = 0;
        let mut dropped: u32 = 0;
        let mut spent = std::time::Duration::ZERO;

        let flush_pass = |vello: &mut vello::Renderer,
                          scene: &mut Scene,
                          batch: &mut encode::Batch,
                          images: Option<&Images>,
                          compositor: &mut Option<Compositor>,
                          passes: &mut usize,
                          used_words: &mut u32,
                          spent: &mut std::time::Duration| {
            let t = std::time::Instant::now();
            batch.flush(scene);
            let comp = compositor.get_or_insert_with(|| Compositor::new(device, size));
            comp.ensure(device, size);
            let params = RenderParams {
                base_color: if *passes == 0 { bg } else { Color::TRANSPARENT },
                width: size[0],
                height: size[1],
                antialiasing_method: AaConfig::Area,
            };
            if *passes == 0 {
                vello.render_to_texture(device, queue, scene, &comp.a.1, &params).expect("vello 渲染失败");
            } else {
                vello.render_to_texture(device, queue, scene, &comp.b.1, &params).expect("vello 渲染失败");
                comp.blend(device, queue, &comp.a.1, &comp.b.1, &comp.c.1, size);
                std::mem::swap(&mut comp.a, &mut comp.c);
            }
            *passes += 1;
            scene.reset();
            if let Some(i) = images {
                i.keep_atlas(scene);
            }
            *used_words = 4;
            *spent += t.elapsed();
        };

        for p in &list.items {
            let at_top = self.turns.is_empty() && skipped_clips.is_empty();
            match p {
                Prim::Unclip => {
                    if let Some(skipped) = skipped_clips.pop() {
                        if !skipped {
                            used_words = used_words.saturating_add(self.batch.flush(&mut self.scene));
                            encode::prim(&mut self.scene, &mut self.text, &mut self.tiles, self.images.as_mut(), &mut self.turns, &mut self.scratch, p);
                        }
                    }
                    continue;
                }
                Prim::Unlayer => {
                    if let Some(skipped) = skipped_clips.pop() {
                        if !skipped {
                            used_words = used_words.saturating_add(self.batch.flush(&mut self.scene));
                            encode::prim(&mut self.scene, &mut self.text, &mut self.tiles, self.images.as_mut(), &mut self.turns, &mut self.scratch, p);
                        } else {
                            self.turns.pop();
                        }
                    }
                    continue;
                }
                Prim::Turn { .. } => {
                    if at_top && used_words > cap / 2 {
                        flush_pass(&mut self.vello, &mut self.scene, &mut self.batch, self.images.as_ref(), &mut self.compositor, &mut passes, &mut used_words, &mut spent);
                    }
                    used_words = used_words.saturating_add(self.batch.flush(&mut self.scene));
                    encode::prim(&mut self.scene, &mut self.text, &mut self.tiles, self.images.as_mut(), &mut self.turns, &mut self.scratch, p);
                    continue;
                }
                Prim::Unturn => {
                    used_words = used_words.saturating_add(self.batch.flush(&mut self.scene));
                    encode::prim(&mut self.scene, &mut self.text, &mut self.tiles, self.images.as_mut(), &mut self.turns, &mut self.scratch, p);
                    continue;
                }
                _ => {}
            }
            let in_skipped = skipped_clips.last().copied().unwrap_or(false);
            if matches!(p, Prim::Clip { .. } | Prim::Layer { .. }) {
                let cost = encode::info_words(p);
                // 顶层开启新裁剪/透明层前，若当前批已过半则先分批提交，为层内全部内容留出完整预算。
                if at_top && used_words > 4 && (used_words > cap / 2 || used_words.saturating_add(cost) > cap) {
                    flush_pass(&mut self.vello, &mut self.scene, &mut self.batch, self.images.as_ref(), &mut self.compositor, &mut passes, &mut used_words, &mut spent);
                }
                let over = in_skipped || used_words.saturating_add(cost) > cap;
                skipped_clips.push(over);
                if over {
                    dropped += 1;
                    if let Prim::Layer { transform, .. } = p {
                        let base = self.turns.last().copied().unwrap_or(vello::kurbo::Affine::IDENTITY);
                        self.turns.push(base * vello::kurbo::Affine::new(transform.map(f64::from)));
                    }
                    continue;
                }
                used_words = used_words.saturating_add(self.batch.flush(&mut self.scene));
                encode::prim(&mut self.scene, &mut self.text, &mut self.tiles, self.images.as_mut(), &mut self.turns, &mut self.scratch, p);
                used_words = used_words.saturating_add(cost);
                continue;
            }
            if in_skipped {
                continue;
            }
            if at_top && encode::offscreen(p, view) {
                continue;
            }
            let cost = encode::info_words(p);
            if used_words.saturating_add(cost) > cap {
                if at_top && used_words > 4 {
                    flush_pass(&mut self.vello, &mut self.scene, &mut self.batch, self.images.as_ref(), &mut self.compositor, &mut passes, &mut used_words, &mut spent);
                } else {
                    dropped += 1;
                    continue;
                }
            }
            let (batched, flushed) = self.batch.add(&mut self.scene, !self.turns.is_empty(), p);
            used_words = used_words.saturating_add(flushed);
            if !batched {
                encode::prim(&mut self.scene, &mut self.text, &mut self.tiles, self.images.as_mut(), &mut self.turns, &mut self.scratch, p);
                used_words = used_words.saturating_add(cost);
            }
        }
        self.batch.flush(&mut self.scene);
        if let Some(i) = &mut self.images {
            i.end();
        }
        self.text.sweep();
        self.tiles.sweep();
        let t = std::time::Instant::now();
        if dropped > 0 {
            eprintln!("单层图元数超过 vello 缓冲上限，嵌套层内跳过 {dropped} 个图元");
        }
        let total = if passes == 0 {
            let params = RenderParams { base_color: bg, width: size[0], height: size[1], antialiasing_method: AaConfig::Area };
            self.vello.render_to_texture(device, queue, &self.scene, target, &params).expect("vello 渲染失败");
            1
        } else {
            let comp = self.compositor.as_ref().expect("多批渲染必已初始化合成器");
            let params = RenderParams { base_color: Color::TRANSPARENT, width: size[0], height: size[1], antialiasing_method: AaConfig::Area };
            self.vello.render_to_texture(device, queue, &self.scene, &comp.b.1, &params).expect("vello 渲染失败");
            comp.blend(device, queue, &comp.a.1, &comp.b.1, target, size);
            passes + 1
        };
        self.split = Split { vello: spent + t.elapsed(), passes: total, dropped };
        total
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_merges_consecutive_same_lines_into_single_stroke() {
        let mut scene = Scene::new();
        let mut batch = encode::Batch::default();
        let mut flushed_total = 0u32;
        for i in 0..500 {
            let y = i as f32 * 8.0;
            let p = Prim::Line { points: vec![[0.0, y], [100.0, y]], color: [0.2, 0.4, 0.8, 0.4], width: 1.0 };
            let (added, flushed) = batch.add(&mut scene, false, &p);
            assert!(added);
            flushed_total += flushed;
        }
        flushed_total += batch.flush(&mut scene);
        assert_eq!(flushed_total, 1, "500 条同色同宽格线应合并为 1 个绘制对象");
    }

    #[test]
    fn offscreen_culls_far_lines_and_keeps_visible_ones() {
        let view = [0.0, 0.0, 1280.0, 800.0];
        let far = Prim::Line { points: vec![[-500.0, -200.0], [-100.0, -200.0]], color: [0.0; 4], width: 1.0 };
        let vis = Prim::Line { points: vec![[-100.0, 100.0], [200.0, 100.0]], color: [0.0; 4], width: 1.0 };
        assert!(encode::offscreen(&far, view));
        assert!(!encode::offscreen(&vis, view));
    }

    #[test]
    fn multipass_matches_single_pass_without_dropping() {
        let (device, queue) = crate::device::headless().expect("没有可用显卡");
        let mut r = Renderer::new(&device);
        let mut list = DrawList { background: [0.95, 0.94, 0.90, 1.0], items: Vec::new() };
        // 放 30 个不同颜色的圆角块（每块 1 word）与半透明叠层，用极小上限强迫分成多批，验证与单批像素完全一致。
        for i in 0..30 {
            let x = (i % 6) as f32 * 20.0 + 4.0;
            let y = (i / 6) as f32 * 20.0 + 4.0;
            list.items.push(Prim::Fill {
                rect: [x, y, x + 16.0, y + 16.0],
                radius: 4.0,
                corner: 1.0,
                color: [(i as f32 / 30.0), 0.35, 1.0 - (i as f32 / 30.0), if i % 2 == 0 { 1.0 } else { 0.6 }],
            });
        }
        let tex_single = crate::readback::target(&device, 128, 128, wgpu::TextureFormat::Rgba8Unorm);
        let tex_multi = crate::readback::target(&device, 128, 128, wgpu::TextureFormat::Rgba8Unorm);
        let p1 = r.render_with_cap(&device, &queue, &list, &tex_single.create_view(&Default::default()), [128, 128], 10_000);
        let p2 = r.render_with_cap(&device, &queue, &list, &tex_multi.create_view(&Default::default()), [128, 128], 12);
        assert_eq!(p1, 1);
        assert!(p2 >= 3, "极小上限下应自动分成多批渲染，实际批次={p2}");
        let px1 = crate::readback::read(&device, &queue, &tex_single);
        let px2 = crate::readback::read(&device, &queue, &tex_multi);
        let max_diff = px1.iter().zip(&px2).map(|(&a, &b)| a.abs_diff(b)).max().unwrap_or(0);
        assert!(max_diff <= 2, "多批合成结果应与单批像素一致（允许 8-bit 舍入误差 <=2），实际最大差={max_diff}");
    }
}
