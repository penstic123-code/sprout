//! 附件取文字（design/inbox.md 5.5）：文件 → 每页的文字和行框（页面坐标，见 `kb_domain::extract::Page`）。
//! 按扩展名查 `FORMATS`，加一种格式加一行。活都在文档线程上、排在队列最低一档（`Tier::Import`）做：
//! `Job::Hash` 读一遍文件算内容哈希、数页，`Job::Extract` 取一页。排队、收结果、交给存储的是 `Extractor`（feed.rs）。

mod feed;
mod ocr;
mod pdf;
mod settings;

pub use feed::Extractor;
pub use settings::Settings;
pub(crate) use ocr::Ocr;

use std::{fs, path::Path};

use kb_domain::extract::Page;

use crate::{pdf::Docs, Book};

/// 一种格式：有几页、取第几页。
struct Format {
    pages: fn(&mut Ctx, &Book) -> Result<u32, String>,
    page: fn(&mut Ctx, &Book, u32, &Settings) -> Result<Page, String>,
}

const PDF: Format = Format { pages: pdf::pages, page: pdf::page };
/// 图片一张算一页，整张交给 OCR。解码归 Windows 的 WIC，它认的格式这里都能收。
const IMAGE: Format = Format { pages: |_, _| Ok(1), page: |cx, book, _, _| cx.ocr.file(book) };

/// 扩展名（小写）→ 格式。
const FORMATS: [(&str, &Format); 8] = [
    ("pdf", &PDF),
    ("png", &IMAGE),
    ("jpg", &IMAGE),
    ("jpeg", &IMAGE),
    ("bmp", &IMAGE),
    ("gif", &IMAGE),
    ("tif", &IMAGE),
    ("tiff", &IMAGE),
];

fn format(path: &Path) -> Option<&'static Format> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    FORMATS.iter().find(|(e, _)| *e == ext).map(|(_, f)| *f)
}

/// 这个文件取不取得了文字（按扩展名）。
pub fn supported(path: &Path) -> bool {
    format(path).is_some()
}

/// 文档线程上做取字要用的东西：PDFium（绑不上时是那个错）、OCR 引擎（第一次用时才建）。
pub(crate) struct Ctx<'d, 'a> {
    pub docs: &'d mut Result<Docs<'a>, String>,
    pub ocr: &'d mut Ocr,
}

impl<'a> Ctx<'_, 'a> {
    fn docs(&mut self) -> Result<&mut Docs<'a>, String> {
        self.docs.as_mut().map_err(|e| e.clone())
    }
}

/// `Job::Hash`：文件内容哈希（`fnv64_bytes`，`extract` 表的键）和页数。
pub(crate) fn hash(cx: &mut Ctx, book: &Book) -> Result<(u64, u32), String> {
    let f = format(book).ok_or("不认识的格式")?;
    let bytes = fs::read(&**book).map_err(|e| e.to_string())?;
    Ok((kb_domain::fnv64_bytes(&bytes), (f.pages)(cx, book)?))
}

/// `Job::Extract`：取一页。
pub(crate) fn page(cx: &mut Ctx, book: &Book, page: u32, s: &Settings) -> Result<Page, String> {
    (format(book).ok_or("不认识的格式")?.page)(cx, book, page, s)
}

