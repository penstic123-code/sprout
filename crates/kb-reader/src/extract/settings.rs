//! 取文字的设置：默认值在 `assets/reader/defaults.toml`，知识库 `settings.toml` 的 `[import]` 逐项覆盖（kb-settings）。

use std::path::Path;

use serde::Deserialize;

const DEFAULTS: &str = include_str!("../../../../assets/reader/defaults.toml");

/// 跟着每件取字的活交给文档线程（文档线程不认识知识库）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Settings {
    /// PDF 一页的文字层少于这么多字（不算空白）就当扫描页做 OCR。
    pub pdf_min_chars: u32,
    /// 扫描页画成位图的分辨率（每英寸像素）。
    pub ocr_dpi: u32,
}

impl Settings {
    pub fn load(vault: Option<&Path>) -> Result<Settings, String> {
        let mut all = kb_settings::load(DEFAULTS, vault)?;
        match all.remove("import") {
            Some(t) => t.try_into().map_err(|e| format!("取文字设置不对：{e}")),
            None => Err("取文字设置缺 [import]".into()),
        }
    }
}
