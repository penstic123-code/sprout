//! 实验 8.3：离屏生成高分屏文字对比图到 spikes/out/，不开窗口。
//! 每档系统缩放一张：vello（无 hinting）/ vello（hinting）/ glyphon / 系统 GDI 参考。
//! 另有一张缩放动画中间帧的叠放图，看字形和基线会不会跳。

mod device;
mod glyphon_block;
mod image;
mod samples;
mod vello_block;

use combo::readback;
use image::Img;

fn main() {
    let (dev, q) = device::new();
    let mut vb = vello_block::VelloBlock::new(&dev);
    let mut gb = glyphon_block::GlyphonBlock::new(&dev);
    let out = readback::out_dir();

    for dpr in samples::DPRS {
        let pct = (dpr * 100.0).round() as u32;
        let mut parts = vec![
            vb.render(&dev, &q, &format!("vello  {pct}%"), dpr, false),
            vb.render(&dev, &q, &format!("vello + hinting  {pct}%"), dpr, true),
            gb.render(&dev, &q, &format!("glyphon  {pct}%"), dpr),
        ];
        // 系统参考图由 system_ref.ps1 生成（GDI ClearType，和记事本等原生程序同一套字体渲染）。
        parts.extend(Img::load(&out.join(format!("sys-{pct}.png"))));
        let img = Img::vstack(&parts);
        readback::save_png(&out.join(format!("8.3-{pct}.png")), img.w, img.h, &img.px);
    }

    // 缩放动画：125% 屏幕上，白板缩放经过几个非整数倍率（动画中关 hinting）。
    let frames: Vec<Img> = samples::ZOOMS
        .iter()
        .map(|z| vb.render(&dev, &q, &format!("zoom {z:.2}"), 1.25 * z, false))
        .collect();
    let img = Img::vstack(&frames);
    readback::save_png(&out.join("8.3-zoom.png"), img.w, img.h, &img.px);
    println!("已写入 {}", out.display());
}
