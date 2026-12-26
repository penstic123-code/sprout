//! 附件取文字（design/inbox.md 5.5）：文件 → 每页的文字和行框（页面坐标，见 `kb_domain::extract::Page`）。
//! 哪些格式能取字归 `kb_domain::extract::format`，这里按它分派到 PDF / 图片的做法。活都在文档线程上、排在队列最低一档（`Tier::Import`）做：
//! `Job::Hash` 读一遍文件算内容哈希（不打开文档），`Job::Pages` 数页，`Job::Extract` 取一页。排队、收结果、交给存储的是 `Extractor`（feed.rs）。

mod feed;
#[cfg(windows)]
mod ocr;
#[cfg(not(windows))]
#[path = "ocr_none.rs"]
mod ocr;
mod pdf;
mod settings;

pub use feed::Extractor;
pub use settings::Settings;
pub(crate) use ocr::Ocr;

use std::{fs, path::Path};

use kb_domain::extract::{FileStamp, Page};

use crate::{
    epub::EpubBlock,
    pdf::Docs,
    thread::{open_epub, EpubCache},
    Book,
};

/// 一种格式的做法：有几页、取第几页。
struct Format {
    pages: fn(&mut Ctx, &Book) -> Result<u32, String>,
    page: fn(&mut Ctx, &Book, u32, &Settings) -> Result<Page, String>,
}

const PDF: Format = Format { pages: pdf::pages, page: pdf::page };
/// 图片一张算一页，整张交给 OCR。
const IMAGE: Format = Format { pages: |_, _| Ok(1), page: |cx, book, _, _| cx.ocr.file(book) };
/// EPUB 按章取文字：一章一页，行坐标为占位 0（书内按章/CFI 定位）。
const EPUB: Format = Format { pages: epub_pages, page: epub_page };

fn format(path: &Path) -> Option<&'static Format> {
    match kb_domain::extract::format(path.file_name()?.to_str()?)? {
        kb_domain::extract::Format::Pdf => Some(&PDF),
        kb_domain::extract::Format::Image => Some(&IMAGE),
        kb_domain::extract::Format::Epub => Some(&EPUB),
    }
}

/// 这个文件取不取得了文字（按扩展名）。
pub fn supported(path: &Path) -> bool {
    format(path).is_some()
}

/// 文档线程上做取字要用的东西：PDFium（绑不上时是那个错）、OCR 引擎（第一次用时才建）、EPUB 缓存。
pub(crate) struct Ctx<'d, 'a> {
    pub docs: &'d mut Result<Docs<'a>, String>,
    pub ocr: &'d mut Ocr,
    pub epubs: &'d mut EpubCache,
}

impl<'a> Ctx<'_, 'a> {
    fn docs(&mut self) -> Result<&mut Docs<'a>, String> {
        self.docs.as_mut().map_err(|e| e.clone())
    }
}

fn epub_pages(cx: &mut Ctx, book: &Book) -> Result<u32, String> {
    let (doc, _) = open_epub(cx.epubs, book, false)?;
    Ok(doc.chapters.len().max(1) as u32)
}

fn epub_page(cx: &mut Ctx, book: &Book, page: u32, _: &Settings) -> Result<Page, String> {
    let (doc, _) = open_epub(cx.epubs, book, false)?;
    if doc.chapters.is_empty() && page == 0 {
        return Ok(Page::new(Vec::new(), "epub".into()));
    }
    let ch = doc.chapters.get(page as usize).ok_or_else(|| format!("EPUB 没有第 {} 章", page + 1))?;
    let mut lines = Vec::new();
    for block in &ch.blocks {
        let text = match block {
            EpubBlock::Heading { text, .. }
            | EpubBlock::Paragraph { text, .. }
            | EpubBlock::Quote { text, .. }
            | EpubBlock::Code { text, .. }
            | EpubBlock::ListItem { text, .. } => text,
        };
        for line in text.lines() {
            if !line.trim().is_empty() {
                lines.push((line.to_string(), [0.0; 4]));
            }
        }
    }
    Ok(Page::new(lines, "epub".into()))
}

/// `Job::Hash`：文件内容哈希（`fnv64_bytes`，`extract` 表的键）和读之前的大小、修改时间。
/// 先取戳再读：读的途中文件又变了，记下的是旧戳，下次打开比对不上会再算一遍，不会把新内容当成旧的。
pub(crate) fn hash(book: &Book) -> Result<(u64, FileStamp), String> {
    let stamp = FileStamp::of(&fs::metadata(&**book).map_err(|e| e.to_string())?);
    let bytes = fs::read(&**book).map_err(|e| e.to_string())?;
    Ok((kb_domain::fnv64_bytes(&bytes), stamp))
}

/// `Job::Pages`：页数。
pub(crate) fn pages(cx: &mut Ctx, book: &Book) -> Result<u32, String> {
    (format(book).ok_or("不认识的格式")?.pages)(cx, book)
}

/// `Job::Extract`：取一页。
pub(crate) fn page(cx: &mut Ctx, book: &Book, page: u32, s: &Settings) -> Result<Page, String> {
    (format(book).ok_or("不认识的格式")?.page)(cx, book, page, s)
}

