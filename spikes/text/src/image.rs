//! 最小的 RGBA 图：上下拼接、读 PNG。只为把几种渲染结果拼成一张对比图。

pub struct Img {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Img {
    /// 上下拼接，宽度取最大，窄的右侧补白。
    pub fn vstack(parts: &[Img]) -> Img {
        let w = parts.iter().map(|p| p.w).max().unwrap_or(0);
        let mut px = Vec::new();
        for p in parts {
            for y in 0..p.h {
                let row = &p.px[(y * p.w * 4) as usize..][..(p.w * 4) as usize];
                px.extend_from_slice(row);
                px.resize(px.len() + ((w - p.w) * 4) as usize, 255);
            }
        }
        Img { w, h: px.len() as u32 / (w * 4).max(1), px }
    }

    /// 读一张 PNG（系统参考图），统一成 RGBA8。
    pub fn load(path: &std::path::Path) -> Option<Img> {
        let mut dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).ok()?));
        dec.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
        let mut r = dec.read_info().ok()?;
        let mut buf = vec![0; r.output_buffer_size()?];
        let info = r.next_frame(&mut buf).ok()?;
        buf.truncate(info.buffer_size());
        Some(Img { w: info.width, h: info.height, px: buf })
    }
}
