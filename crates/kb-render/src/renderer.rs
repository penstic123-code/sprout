//! 一个 vello 渲染器：把一帧的 DrawList 画到一张存储纹理上（Rgba8Unorm）。
//! 上屏（拷到 surface）由调用方做，所以窗口和离屏截图走同一条路。

use std::{collections::HashSet, path::PathBuf, sync::Arc};

use kb_scene::{DrawList, draw::Prim};
use vello::{AaConfig, AaSupport, RenderParams, RendererOptions, Scene, peniko::Color};

/// vello 0.12 内部 `bin_data` 固定容量为 `1 << 18 = 262_144` u32，若 `layout.bin_data_start` 越过该上限会直接下溢 panic（linebender/vello#788）。
/// 在编码阶段跟踪 draw-info 字数并留出充足分箱余量，避免极端场景下闪退。
const MAX_DRAW_INFO_WORDS: u32 = 200_000;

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
    batch: encode::Batch,
    scratch: encode::Scratch,
    turns: Vec<vello::kurbo::Affine>,
    /// 位图：接上知识库（set_images）之前没有，Prim::Image 不画。
    images: Option<Images>,
}

impl Renderer {
    pub fn new(device: &wgpu::Device) -> Self {
        let opts = RendererOptions { antialiasing_support: AaSupport::area_only(), ..Default::default() };
        let vello = vello::Renderer::new(device, opts).expect("vello 初始化失败");
        Self { vello, scene: Scene::new(), text: TextCache::default(), tiles: Tiles::default(), batch: encode::Batch::default(), scratch: encode::Scratch::default(), turns: Vec::new(), images: None }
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
        self.scene.reset();
        self.turns.clear();
        let view = [0.0, 0.0, size[0] as f32, size[1] as f32];
        if let Some(i) = &mut self.images {
            i.begin(&mut self.scene);
        }
        let mut used_words: u32 = 4; // 预留 keep_atlas 占位
        let mut skipped_clips: Vec<bool> = Vec::new();
        for p in &list.items {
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
                Prim::Turn { .. } | Prim::Unturn => {
                    used_words = used_words.saturating_add(self.batch.flush(&mut self.scene));
                    encode::prim(&mut self.scene, &mut self.text, &mut self.tiles, self.images.as_mut(), &mut self.turns, &mut self.scratch, p);
                    continue;
                }
                _ => {}
            }
            let in_skipped = skipped_clips.last().copied().unwrap_or(false);
            if matches!(p, Prim::Clip { .. } | Prim::Layer { .. }) {
                let over = in_skipped || used_words.saturating_add(encode::info_words(p)) > MAX_DRAW_INFO_WORDS;
                skipped_clips.push(over);
                if over {
                    if let Prim::Layer { transform, .. } = p {
                        let base = self.turns.last().copied().unwrap_or(vello::kurbo::Affine::IDENTITY);
                        self.turns.push(base * vello::kurbo::Affine::new(transform.map(f64::from)));
                    }
                    continue;
                }
                used_words = used_words.saturating_add(self.batch.flush(&mut self.scene));
                encode::prim(&mut self.scene, &mut self.text, &mut self.tiles, self.images.as_mut(), &mut self.turns, &mut self.scratch, p);
                used_words = used_words.saturating_add(encode::info_words(p));
                continue;
            }
            if in_skipped {
                continue;
            }
            if self.turns.is_empty() && skipped_clips.is_empty() && encode::offscreen(p, view) {
                continue;
            }
            let cost = encode::info_words(p);
            if used_words.saturating_add(cost) > MAX_DRAW_INFO_WORDS {
                continue;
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
        let params = RenderParams {
            base_color: Color::new(list.background),
            width: size[0],
            height: size[1],
            antialiasing_method: AaConfig::Area,
        };
        self.vello.render_to_texture(device, queue, &self.scene, target, &params).expect("vello 渲染失败");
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
}
