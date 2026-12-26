//! 一份绘制清单画成 PNG（发布版也用，不依赖 shots 特性）：自己起一个无窗口设备和渲染器，画完读回存盘。
//! 给"笔迹存为图片"这种用户点一下的导出用：调用方放在自己的后台线程上，界面线程不等它；
//! 不借窗口的设备，免得和正在出帧的 vello 抢同一个渲染器。

use std::path::{Path, PathBuf};

use kb_scene::DrawList;

use crate::{device, readback, renderer::Renderer};

/// 在现成的设备和渲染器上把清单画成 RGBA8（行紧密排列）：离屏截图、导出、示例共用这一份建纹理 → 画 → 读回。
/// `settle` 为真时，位图在后台解，等解完再画一遍（截图和带图白板导出不能停在占位上）。
pub fn render_rgba(device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, list: &DrawList, size: [u32; 2], settle: bool) -> Vec<u8> {
    let tex = readback::target(device, size[0], size[1], wgpu::TextureFormat::Rgba8Unorm);
    let view = tex.create_view(&Default::default());
    renderer.render(device, queue, list, &view, size);
    if settle && renderer.wait_images() {
        renderer.render(device, queue, list, &view, size);
    }
    readback::read(device, queue, &tex)
}

/// 这台设备画得了、读回得了的最长边：纹理上限，和读回缓冲（每行按 256 字节对齐）放得下的行数，取小的。
fn max_side(device: &wgpu::Device, w: u32) -> u32 {
    let l = device.limits();
    let row = u64::from(w * 4).div_ceil(256) * 256;
    let rows = l.max_buffer_size / row;
    l.max_texture_dimension_2d.min(rows.min(u64::from(u32::MAX)) as u32)
}

/// 画成 RGBA8（行紧密排列），可选接上知识库根目录以解码嵌入照片。
pub fn rgba_in(list: &DrawList, size: [u32; 2], root: Option<PathBuf>) -> Result<Vec<u8>, String> {
    let (device, queue) = device::headless()?;
    if size[0].max(size[1]) > max_side(&device, size[0]) {
        return Err(format!("图太大（{}×{}），这块显卡放不下", size[0], size[1]));
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut renderer = Renderer::new(&device);
        let settle = if let Some(r) = root {
            renderer.set_images(r, 64 << 20, || {});
            true
        } else {
            false
        };
        render_rgba(&device, &queue, &mut renderer, list, size, settle)
    }))
    .map_err(|_| "显卡出错".to_string())
}

/// 画成 RGBA8（行紧密排列，无知识库位图）。
pub fn rgba(list: &DrawList, size: [u32; 2]) -> Result<Vec<u8>, String> {
    rgba_in(list, size, None)
}

/// 画成 PNG 存到 path（目录不在会建），可选接上知识库根目录以解码嵌入照片。
pub fn png_in(list: &DrawList, size: [u32; 2], root: Option<PathBuf>, path: &Path) -> Result<(), String> {
    let px = rgba_in(list, size, root)?;
    readback::save_png(path, size[0], size[1], &px).map_err(|e| e.to_string())
}

/// 画成 PNG 存到 path（目录不在会建）。
pub fn png(list: &DrawList, size: [u32; 2], path: &Path) -> Result<(), String> {
    png_in(list, size, None, path)
}
