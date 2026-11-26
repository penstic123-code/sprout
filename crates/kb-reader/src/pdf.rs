//! 对 PDFium 的全部调用（只在文档线程上跑）：绑定 dll、开书、页尺寸、渲染、文字层。

use std::path::Path;

use pdfium_render::prelude::{PdfBitmap, PdfBitmapFormat, PdfDocument, PdfRenderConfig, Pdfium, PdfiumError};

use crate::{
    Book,
    text::{Char, TextLayer},
};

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

/// 绑定 `dir` 里的 pdfium.dll（冷启动约半秒，所以在文档线程上做）。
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
