//! 从附件里取出的文字（design/inbox.md 5.5）：一页一份，按文件内容哈希（`fnv64_bytes`）存进 `extract` 表。
//! 取字在 kb-reader 的 `extract/`（PDF 走 PDFium 文字层，图片和扫描页走 OCR），存取经 `Store`。

/// 一页取出的文字。页从 0 数（PDF 的页序；图片只有第 0 页）。
#[derive(Clone, PartialEq, Debug)]
pub struct Page {
    /// 一行一个 `\n`，第 i 行对应 `lines[i]`。
    pub text: String,
    /// 每行的框 `[左, 下, 宽, 高]`：原点在左下、y 向上，和 PDF 用户空间同一种约定，
    /// 所以检索命中能直接画成书上的位置。单位：PDF 是点，图片是原图像素。
    pub lines: Vec<[f32; 4]>,
    /// 谁取的："pdfium"，或 "ocr:<识别语言>"（如 "ocr:zh-Hans-CN"）。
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
