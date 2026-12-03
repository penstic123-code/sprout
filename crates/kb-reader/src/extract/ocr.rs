//! 图片和扫描页的 OCR：Windows 自带的 Windows.Media.Ocr（design/inbox.md 5.5），本地、不联网。
//! 只在文档线程上用；WinRT 的异步调用在这里直接等（`join`），文档线程本来就一次做一件。
//! 引擎第一次用时建：有中文识别组件（随中文语言包装）就认中文，否则按用户语言，都没有就不认（`max_side` 为 None）。

use std::path::Path;

use kb_domain::extract::Page;
use windows::{
    Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode, ExifOrientationMode, SoftwareBitmap},
    Media::Ocr::{OcrEngine, OcrResult},
    Storage::{FileAccessMode, StorageFile, Streams::DataWriter},
    core::HSTRING,
};

use crate::pdf::Bitmap;

#[derive(Default)]
pub(crate) struct Ocr {
    /// None = 还没试过建；Some(None) = 这台电脑没有能用的识别语言。
    engine: Option<Option<(OcrEngine, String)>>,
}

impl Ocr {
    fn engine(&mut self) -> Option<&(OcrEngine, String)> {
        self.engine.get_or_insert_with(|| create().ok()).as_ref()
    }

    /// 引擎收的最大边（像素）；没有引擎是 None。
    pub fn max_side(&mut self) -> Option<u32> {
        self.engine()?;
        OcrEngine::MaxImageDimension().ok()
    }

    /// 认一个图片文件。框是原图像素（已按 EXIF 转正），原点左下、y 向上。
    pub fn file(&mut self, path: &Path) -> Result<Page, String> {
        let (engine, lang) = self.engine().ok_or(NONE)?;
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        file(engine, lang, &path).map_err(|e| e.message())
    }

    /// 认一张 RGBA 位图（扫描页）。框是位图像素，原点左上、y 向下：换成页面坐标归调用方。
    pub fn rgba(&mut self, image: &Bitmap) -> Result<Page, String> {
        let (engine, lang) = self.engine().ok_or(NONE)?;
        rgba(engine, lang, image).map_err(|e| e.message())
    }
}

const NONE: &str = "这台电脑没有 OCR 识别语言";

fn file(engine: &OcrEngine, lang: &str, path: &Path) -> windows::core::Result<Page> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&file.OpenAsync(FileAccessMode::Read)?.join()?)?.join()?;
    let (w, h) = (decoder.OrientedPixelWidth()?, decoder.OrientedPixelHeight()?);
    // 大于引擎收的最大边就等比缩小，框再按同一个比例放回原图
    let k = (OcrEngine::MaxImageDimension()? as f32 / w.max(h) as f32).min(1.0);
    let t = BitmapTransform::new()?;
    t.SetScaledWidth(((decoder.PixelWidth()? as f32 * k).round() as u32).max(1))?;
    t.SetScaledHeight(((decoder.PixelHeight()? as f32 * k).round() as u32).max(1))?;
    let bitmap = decoder
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &t,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?;
    let back = w as f32 / bitmap.PixelWidth()? as f32;
    let mut page = lines(&engine.RecognizeAsync(&bitmap)?.join()?, lang)?;
    for r in &mut page.lines {
        *r = [r[0] * back, h as f32 - (r[1] + r[3]) * back, r[2] * back, r[3] * back];
    }
    Ok(page)
}

fn rgba(engine: &OcrEngine, lang: &str, image: &Bitmap) -> windows::core::Result<Page> {
    let bgra: Vec<u8> = image.rgba.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, image.width as i32, image.height as i32)?;
    lines(&engine.RecognizeAsync(&bitmap)?.join()?, lang)
}

/// 认出的每行：词拼成的文字和词框的并集（`[左, 上, 宽, 高]`，像素，y 向下）。
/// 不用 `OcrLine::Text`：它在每个汉字之间都插空格（实测，docs/review/2026-11-26-in2-ocr.md），这里只在两边都不是宽字时才隔一个空格。
fn lines(result: &OcrResult, lang: &str) -> windows::core::Result<Page> {
    let mut out = Vec::new();
    for line in result.Lines()? {
        let (mut text, mut rect) = (String::new(), None::<[f32; 4]>);
        for w in line.Words()? {
            let word = w.Text()?.to_string();
            if text.chars().last().is_some_and(|a| !wide(a)) && word.chars().next().is_some_and(|b| !wide(b)) {
                text.push(' ');
            }
            text.push_str(&word);
            let r = w.BoundingRect()?;
            let r = [r.X, r.Y, r.Width, r.Height];
            rect = Some(rect.map_or(r, |a| super::pdf::union(a, r)));
        }
        if let Some(rect) = rect {
            out.push((text, rect));
        }
    }
    Ok(Page::new(out, format!("ocr:{lang}")))
}

/// 中日韩文字、它们的标点和全角符号：这些字之间不用空格隔开。
fn wide(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x2FFFF)
}

/// 中文识别组件在就用中文（这台电脑的 `C:\Windows\OCR\zh-cn`），否则按用户的语言设置。
fn create() -> windows::core::Result<(OcrEngine, String)> {
    let zh = OcrEngine::AvailableRecognizerLanguages()?.into_iter().find(|l| l.LanguageTag().is_ok_and(|t| t.to_string().starts_with("zh")));
    let engine = match zh {
        Some(l) => OcrEngine::TryCreateFromLanguage(&l)?,
        None => OcrEngine::TryCreateFromUserProfileLanguages()?,
    };
    let lang = engine.RecognizerLanguage()?.LanguageTag()?.to_string();
    Ok((engine, lang))
}
