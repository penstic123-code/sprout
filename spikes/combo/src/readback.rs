//! 离屏截图：建一张可读回的纹理，画完后拷回内存存成 PNG。
//! 让实验不用开窗口、不用人截屏也能留下图（8.1 的自检图、8.3 的对比图都用它）。

use std::path::Path;

/// 建一张能当渲染目标、也能拷回 CPU 的纹理。
pub fn target(device: &wgpu::Device, w: u32, h: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("capture"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        // vello 直接写入要 STORAGE_BINDING，但 Bgra8 一般不支持存储，只给 Rgba8 加。
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::COPY_SRC
            | if format == wgpu::TextureFormat::Rgba8Unorm {
                wgpu::TextureUsages::STORAGE_BINDING
            } else {
                wgpu::TextureUsages::empty()
            },
        view_formats: &[],
    })
}

/// 读回纹理，返回 RGBA8 像素（行紧密排列）。
pub fn read(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture) -> Vec<u8> {
    let (w, h) = (tex.width(), tex.height());
    // wgpu 要求每行字节数按 256 对齐，读回后再去掉填充。
    let row = (w * 4).div_ceil(256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (row * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
        },
        tex.size(),
    );
    queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("读回失败"));
    device.poll(wgpu::PollType::wait_indefinitely()).expect("等待 GPU 失败");
    let data = buf.slice(..).get_mapped_range().expect("映射失败");
    let bgra = matches!(tex.format(), wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let line = &data[(y * row) as usize..][..(w * 4) as usize];
        for px in line.chunks_exact(4) {
            let [a, b, c, d] = [px[0], px[1], px[2], px[3]];
            out.extend_from_slice(&if bgra { [c, b, a, d] } else { [a, b, c, d] });
        }
    }
    out
}

pub fn save_png(path: &Path, w: u32, h: u32, rgba: &[u8]) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("建输出目录失败");
    }
    let file = std::io::BufWriter::new(std::fs::File::create(path).expect("建 PNG 失败"));
    let mut enc = png::Encoder::new(file, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut wr| wr.write_image_data(rgba)).expect("写 PNG 失败");
}

/// 实验输出目录：spikes/out/
pub fn out_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../out")
}
