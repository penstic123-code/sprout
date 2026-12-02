//! 一份绘制清单画成 PNG（发布版也用，不依赖 shots 特性）：自己起一个无窗口设备和渲染器，画完读回存盘。
//! 给"笔迹存为图片"这种用户点一下的导出用：调用方放在自己的后台线程上，界面线程不等它；
//! 不借窗口的设备，免得和正在出帧的 vello 抢同一个渲染器。

use std::path::Path;

use kb_scene::DrawList;

use crate::{device, readback, renderer::Renderer};

/// 画成 RGBA8（行紧密排列）。显卡、设备、读回出错都是 panic，这里接住当错误回给调用方。
pub fn rgba(list: &DrawList, size: [u32; 2]) -> Result<Vec<u8>, String> {
    std::panic::catch_unwind(|| {
        let (device, queue) = device::headless();
        let mut renderer = Renderer::new(&device);
        let tex = readback::target(&device, size[0], size[1], wgpu::TextureFormat::Rgba8Unorm);
        renderer.render(&device, &queue, list, &tex.create_view(&Default::default()), size);
        readback::read(&device, &queue, &tex)
    })
    .map_err(|_| "显卡出错".to_string())
}

/// 画成 PNG 存到 path（目录不在会建）。
pub fn png(list: &DrawList, size: [u32; 2], path: &Path) -> Result<(), String> {
    let px = rgba(list, size)?;
    std::panic::catch_unwind(|| readback::save_png(path, size[0], size[1], &px)).map_err(|_| "写文件失败".to_string())
}
