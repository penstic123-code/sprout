//! 没有 OCR 的平台（目前是 macOS）：引擎永远建不出来，和"这台电脑没有识别语言"同一条路——扫描页和图片取不到字，其余照常。
//! 以后接 Apple Vision 时只换这个文件，接口和 `ocr.rs` 一样。

use std::path::Path;

use kb_domain::extract::Page;

use crate::pdf::Bitmap;

#[derive(Default)]
pub(crate) struct Ocr;

const NONE: &str = "这个系统暂时没有 OCR";

impl Ocr {
    /// 引擎收的最大边（像素）；没有引擎是 None。
    pub fn max_side(&mut self) -> Option<u32> {
        None
    }

    pub fn file(&mut self, _path: &Path) -> Result<Page, String> {
        Err(NONE.into())
    }

    pub fn rgba(&mut self, _image: &Bitmap) -> Result<Page, String> {
        Err(NONE.into())
    }
}
