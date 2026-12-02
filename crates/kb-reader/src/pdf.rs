//! 对 PDFium 的全部调用（只在文档线程上跑）：绑定 dll、开书、页尺寸、渲染、文字层。

use std::path::Path;

use pdfium_render::prelude::{PdfBitmap, PdfBitmapFormat, PdfBookmark, PdfDocument, PdfRenderConfig, Pdfium, PdfiumError};

use crate::{
    Book,
    select,
    text::{Char, TextLayer},
};

/// PDF 目录（书签）条目：标题、0 起始页码、层级缩进深度。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineItem {
    pub title: String,
    pub page: u32,
    pub depth: u8,
}

/// 书内全文搜索的一条命中：0 起始页码、命中的页面矩形列表、上下文摘要。
#[derive(Clone, Debug, PartialEq)]
pub struct SearchHit {
    pub page: u32,
    pub rects: Vec<[f32; 4]>,
    pub snippet: String,
}

/// 同时开着的书的上限，多了关掉最久没用的（再用时重开，开一本只要几毫秒，不读页面内容）。
/// 阅读页一般一本、导入管线一本，留点余量。
const OPEN: usize = 4;

/// 渲染好的一页，RGBA8，白底。
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// 页被每边切成 `k`×`k` 块后的第 (col, row) 块（行从上数）；`k` 是 1 就是整页。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tile {
    pub k: u32,
    pub col: u32,
    pub row: u32,
}

impl Tile {
    pub const WHOLE: Tile = Tile { k: 1, col: 0, row: 0 };
}

/// 这个系统上 PDFium 库的文件名（pdfium.dll / libpdfium.dylib / libpdfium.so），程序据此在自己旁边找它。
pub fn library_file() -> std::ffi::OsString {
    Pdfium::pdfium_platform_library_name()
}

/// 绑定 `dir` 里的 PDFium 库（冷启动约半秒，所以在文档线程上做）。
pub(crate) fn bind(dir: &Path) -> Result<Pdfium, String> {
    Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(dir)).map(Pdfium::new).map_err(err)
}

pub(crate) struct Docs<'a> {
    pdfium: &'a Pdfium,
    /// 开着的书，最近用过的在前。
    open: Vec<(Book, PdfDocument<'a>)>,
}

impl<'a> Docs<'a> {
    pub fn new(pdfium: &'a Pdfium) -> Self {
        Self { pdfium, open: Vec::new() }
    }

    /// 每页的宽高（点）：PDFium 不加载页面就能取，几百页也是一瞬间。
    pub fn sizes(&mut self, book: &Book) -> Result<Vec<[f32; 2]>, String> {
        let rects = self.doc(book)?.pages().page_sizes().map_err(err)?;
        Ok(rects.iter().map(|r| [r.width().value, r.height().value]).collect())
    }

    /// 提取 PDF 内嵌目录（书签树），按深度优先展平并保留缩进层级。
    pub fn outline(&mut self, book: &Book) -> Vec<OutlineItem> {
        let Ok(doc) = self.doc(book) else { return Vec::new() };
        let mut out = Vec::new();
        // 走到的书签（不只是收下的）一共数这么多：坏文件里书签能成环（兄弟、孩子指回前面的），没有标题的环光数收下的挡不住；
        // 层数也跟着有了上限（每深一层至少走一个书签）。
        let mut left = 1000u32;
        fn walk(bm: Option<PdfBookmark<'_>>, depth: u8, left: &mut u32, out: &mut Vec<OutlineItem>) {
            let mut cur = bm;
            while let Some(node) = cur {
                if *left == 0 {
                    return;
                }
                *left -= 1;
                if let Some(title) = node.title().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
                    && let Some(page) = node.destination().and_then(|d| d.page_index().ok())
                    && let Ok(page) = u32::try_from(page)
                {
                    out.push(OutlineItem { title, page, depth });
                }
                walk(node.first_child(), depth.saturating_add(1), left, out);
                cur = node.next_sibling();
            }
        }
        walk(doc.bookmarks().root(), 0, &mut left, &mut out);
        out
    }

    /// 裁剪渲染 PDF 页面的某个矩形区域 `[x, y, w, h]`（PDF 用户空间点，原点左下），返回编好的 PNG 用于框选截图摘录（编码在文档线程做，不卡界面帧）。
    pub fn crop(&mut self, book: &Book, page: u32, rect: [f32; 4], side: u32) -> Result<Vec<u8>, String> {
        let p = self.doc(book)?.pages().get(page as _).map_err(err)?;
        let (pw, ph) = (p.width().value, p.height().value);
        let [rx, ry, rw, rh] = rect;
        if rw <= 0.5 || rh <= 0.5 {
            return Err("框选区域太小".into());
        }
        let scale = (side as f32 / rw.max(rh)).clamp(2.0, 4.0);
        let (full_w, full_h) = ((pw * scale).round().max(1.0) as i32, (ph * scale).round().max(1.0) as i32);
        let x0 = (rx * scale).floor().clamp(0.0, (full_w - 1) as f32) as i32;
        let y0 = ((ph - (ry + rh)) * scale).floor().clamp(0.0, (full_h - 1) as f32) as i32;
        let x1 = ((rx + rw) * scale).ceil().clamp((x0 + 1) as f32, full_w as f32) as i32;
        let y1 = ((ph - ry) * scale).ceil().clamp((y0 + 1) as f32, full_h as f32) as i32;
        let (cw, ch) = ((x1 - x0).max(1), (y1 - y0).max(1));
        let mut bitmap = PdfBitmap::empty(cw, ch, PdfBitmapFormat::BGRA).map_err(err)?;
        p.render_into_bitmap_with_config(&mut bitmap, &PdfRenderConfig::new().set_target_size(full_w, full_h).set_origin(-x0, -y0)).map_err(err)?;
        let img = image::RgbaImage::from_raw(cw as u32, ch as u32, bitmap.as_rgba_bytes()).ok_or("截图尺寸不对")?;
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
        Ok(png)
    }

    /// 在整本 PDF 的文字层里不区分大小写搜索关键词，返回命中页码、精准行框与上下文摘要（最多 200 条）。
    pub fn search(&mut self, book: &Book, query: &str) -> Result<Vec<SearchHit>, String> {
        let q: Vec<char> = query.trim().to_lowercase().chars().collect();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let count = self.doc(book)?.pages().len();
        let mut hits = Vec::new();
        for idx in 0..count {
            if hits.len() >= 200 {
                break;
            }
            let Ok(page) = u32::try_from(idx) else { continue };
            let Ok(layer) = self.text(book, page) else { continue };
            if layer.chars.len() < q.len() {
                continue;
            }
            let lower: Vec<char> = layer.chars.iter().map(|c| c.ch.to_lowercase().next().unwrap_or(c.ch)).collect();
            let mut i = 0usize;
            while i + q.len() <= lower.len() && hits.len() < 200 {
                if lower[i..i + q.len()] == q[..] {
                    let range = i..i + q.len();
                    let wide = i.saturating_sub(14)..(i + q.len() + 20).min(layer.chars.len());
                    let snippet = select::quote(&layer, wide).replace(['\r', '\n'], " ");
                    hits.push(SearchHit { page, rects: select::rects(&layer, range), snippet });
                    i += q.len();
                } else {
                    i += 1;
                }
            }
        }
        Ok(hits)
    }

    /// 渲染页的一块：整页先按"一块长边 `side` 像素、每边切 `tile.k` 份"定出大小，再只画第 (col, row) 块（PDFium 把页的
    /// 左上角摆在位图外的负偏移上，位图只有一块大，画不到的部分不渲染）。`Tile::WHOLE` 就是整页、长边正好 `side`。
    pub fn render(&mut self, book: &Book, page: u32, side: u32, tile: Tile) -> Result<Bitmap, String> {
        let page = self.doc(book)?.pages().get(page as _).map_err(err)?;
        let scale = (side * tile.k) as f32 / page.width().value.max(page.height().value);
        let (w, h) = ((page.width().value * scale).round() as i32, (page.height().value * scale).round() as i32);
        // 块边界按整页像素等分取整：相邻两块正好接上，没有缝也不重叠
        let edge = |i: u32, full: i32| (i as i64 * full as i64 / tile.k as i64) as i32;
        let (x0, y0) = (edge(tile.col, w), edge(tile.row, h));
        let (x1, y1) = (edge(tile.col + 1, w), edge(tile.row + 1, h));
        let mut bitmap = PdfBitmap::empty(x1 - x0, y1 - y0, PdfBitmapFormat::BGRA).map_err(err)?;
        page.render_into_bitmap_with_config(&mut bitmap, &PdfRenderConfig::new().set_target_size(w, h).set_origin(-x0, -y0)).map_err(err)?;
        Ok(Bitmap { width: (x1 - x0) as u32, height: (y1 - y0) as u32, rgba: bitmap.as_rgba_bytes() })
    }

    /// 逐字的文字层，框用字体的整行高（loose bounds），选区连成一条不会参差。
    pub fn text(&mut self, book: &Book, page: u32) -> Result<TextLayer, String> {
        let page = self.doc(book)?.pages().get(page as _).map_err(err)?;
        let text = page.text().map_err(err)?;
        let chars = text
            .chars()
            .iter()
            .map(|c| {
                let r = c.loose_bounds()?;
                // 映射不出 Unicode 的字形（字体没带 ToUnicode）照样占位置，选区要画到它
                let ch = c.unicode_char().unwrap_or(char::REPLACEMENT_CHARACTER);
                Ok(Char { ch, rect: [r.left().value, r.bottom().value, r.width().value, r.height().value] })
            })
            .collect::<Result<_, PdfiumError>>()
            .map_err(err)?;
        Ok(TextLayer { chars })
    }

    fn doc(&mut self, book: &Book) -> Result<&PdfDocument<'a>, String> {
        match self.open.iter().position(|(b, _)| b == book) {
            Some(i) => self.open[..=i].rotate_right(1),
            None => {
                let doc = self.pdfium.load_pdf_from_file(&**book, None).map_err(err)?;
                self.open.insert(0, (book.clone(), doc));
                self.open.truncate(OPEN);
            }
        }
        Ok(&self.open[0].1)
    }
}

fn err(e: PdfiumError) -> String {
    e.to_string()
}
