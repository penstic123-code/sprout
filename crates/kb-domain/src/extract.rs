//! 从附件里取出的文字（design/inbox.md 5.5）：一页一份，按文件内容哈希（`fnv64_bytes`）存进 `extract` 表。
//! 取字在 kb-reader 的 `extract/`（PDF 走 PDFium 文字层，图片和扫描页走 OCR），存取经 `Store`。
//! 哪些格式能取字只在这里定一份（`format`）：kb-reader 按它分派，`media::attached` 按它挑卡引用的附件。

/// 能取字的三类文件。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// PDFium 文字层，字太少的页画成位图走 OCR。
    Pdf,
    /// 整张交给 OCR（解码归 Windows 的 WIC，它认的格式才列在这里）。
    Image,
    /// EPUB 电子书，按章取正文。
    Epub,
}

/// 扩展名（小写）→ 格式；加一种格式加一行。
const FORMATS: [(&str, Format); 9] = [
    ("pdf", Format::Pdf),
    ("epub", Format::Epub),
    ("png", Format::Image),
    ("jpg", Format::Image),
    ("jpeg", Format::Image),
    ("bmp", Format::Image),
    ("gif", Format::Image),
    ("tif", Format::Image),
    ("tiff", Format::Image),
];

/// 按文件名的扩展名认（不分大小写）；取不了字的是 None。
pub fn format(name: &str) -> Option<Format> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    FORMATS.iter().find(|(e, _)| *e == ext).map(|(_, f)| *f)
}

/// 文件的大小和修改时间：`extract_file` 表按它判断 files/ 里的文件变没变，没变就不重读算哈希。
/// 文档线程算哈希时记一次，打开知识库时补取前比一次，两处用同一个函数。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FileStamp {
    pub size: u64,
    /// 修改时间，从 1970 年起的纳秒；系统给不出时是 0（下次比对必然不同，多算一遍哈希无害）。
    pub mtime: i64,
}

impl FileStamp {
    pub fn of(meta: &std::fs::Metadata) -> FileStamp {
        let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as i64);
        FileStamp { size: meta.len(), mtime }
    }
}

/// 附件里的一页：知识库里的相对路径（如 `files/书.pdf`）和页（从 0 数）。一张卡有几个附件时页码会撞，所以总带着文件。
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FilePage {
    pub file: String,
    pub page: u32,
}

/// 一页取出的文字。页从 0 数（PDF 的页序；图片只有第 0 页）。
#[derive(Clone, PartialEq, Debug)]
pub struct Page {
    /// 一行一个 `\n`，第 i 行对应 `lines[i]`。
    pub text: String,
    /// 每行的框 `[左, 下, 宽, 高]`：原点在左下、y 向上，和 PDF 用户空间同一种约定，
    /// 所以检索命中能直接画成书上的位置。单位：PDF 是点，图片是原图像素。
    pub lines: Vec<[f32; 4]>,
    /// 谁取的："pdfium"、"epub"，或 "ocr:<识别语言>"（如 "ocr:zh-Hans-CN"）。
    pub engine: String,
}

impl Page {
    /// 按行拼一页：行里不会再有换行（取字时已按行切开）。
    pub fn new(lines: Vec<(String, [f32; 4])>, engine: String) -> Page {
        let (text, rects): (Vec<String>, Vec<[f32; 4]>) = lines.into_iter().unzip();
        Page { text: text.join("\n"), lines: rects, engine }
    }
}

/// 一张卡引用的一个附件和它取出的文字（只要字，不要行框）：检索建索引、`read` 的 `files` 用。
/// `pages[i]` 是第 i 页的文字；还没取完字的文件没有 Attachment。
#[derive(Clone, PartialEq, Debug)]
pub struct Attachment {
    pub node: crate::Id,
    /// 知识库里的相对路径，如 `files/书.pdf`。
    pub file: String,
    pub pages: Vec<String>,
}
