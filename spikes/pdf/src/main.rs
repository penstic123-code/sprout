//! 用法：spike-pdf <pdfium.dll 所在目录> <输出目录> <a.pdf> [b.pdf ...]
//! 每份 PDF：页数和页尺寸、整页取字、逐字框数量和前几个字框、按 2 倍渲染第一页存 PNG、计时。
use pdfium_render::prelude::*;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let t = Instant::now();
    let pdfium = Pdfium::new(
        Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&args[1])).expect("加载 pdfium.dll"),
    );
    println!("绑定 dll：{:?}", t.elapsed());
    for path in &args[3..] {
        let t = Instant::now();
        let doc = pdfium.load_pdf_from_file(path, None).expect("打开");
        let pages = doc.pages();
        println!("\n== {path}\n页数 {}，打开 {:?}", pages.len(), t.elapsed());
        for i in 0..pages.len() {
            println!("第 {i} 页尺寸（不加载页）：{:?}", pages.page_size(i).unwrap());
        }
        let page = pages.get(0).unwrap();
        let text = page.text().unwrap();
        println!("取字：{:?}", text.all());
        let chars = text.chars();
        println!("逐字框 {} 个", chars.len());
        for c in chars.iter().take(4) {
            println!("  {:?} {:?}", c.unicode_string(), c.loose_bounds().ok().map(|r| (r.left().value, r.bottom().value, r.width().value, r.height().value)));
        }
        for f in page.fonts().iter() {
            println!("  字体 {:?} 内嵌={:?}", f.family(), f.is_embedded());
        }
        let t = Instant::now();
        let cfg = PdfRenderConfig::new().scale_page_by_factor(2.0);
        let bmp = page.render_with_config(&cfg).unwrap();
        let (w, h) = (bmp.width() as u32, bmp.height() as u32);
        let rgba = bmp.as_rgba_bytes();
        println!("渲染 {w}x{h} {:?}", t.elapsed());
        let name = std::path::Path::new(path).file_stem().unwrap().to_string_lossy().to_string();
        let file = std::fs::File::create(std::path::Path::new(&args[2]).join(format!("{name}.png"))).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.write_header().unwrap().write_image_data(&rgba).unwrap();
    }
}
