//! 粘贴（Ctrl+V）读剪贴板：在命令线程上调（读剪贴板、编 PNG、复制文件都可能慢，不卡界面）。
//! 剪贴板里是文件列表就交出其中的图片、音视频；是图片数据就编成 PNG，经 `Store::import_file` 放进 files/，
//! 名字 `粘贴 <日期 时分>.png`（design/canvas-objects.md「数据」）。交出的是磁盘上的路径，之后和拖进来的文件走同一条路
//! （界面量尺寸、发 attach；attach 再导入同名同内容的文件时复用那份，不会多一份）。

use std::{io::Cursor, path::{Path, PathBuf}, thread, time::Duration};

use kb_domain::{Import, Store, media::{FILES_DIR, Media}};

/// 写入系统剪贴板纯文本：Windows 上剪贴板历史或外部程序可能短暂占用，重试数次避免静默丢失。
pub fn copy_text(text: &str) -> bool {
    let Ok(mut clip) = arboard::Clipboard::new() else { return false };
    for i in 0..10 {
        match clip.set_text(text) {
            Ok(()) => return true,
            Err(arboard::Error::ClipboardOccupied) if i < 9 => thread::sleep(Duration::from_millis(10)),
            Err(_) => return false,
        }
    }
    false
}

/// 读取系统剪贴板纯文本（中文输入法吞键兜底与内部剪贴板比对用）。
pub fn read_text() -> Option<String> {
    let mut clip = arboard::Clipboard::new().ok()?;
    clip.get_text().ok()
}

/// 系统剪贴板此刻是否仍是白板刚写入的那段纯文本（没有被外部截图、文件或新复制的文字覆盖）。
pub fn matches_text(expected: &str, at_copy: u64) -> bool {
    // 外部再次复制相同文字也应按新内容处理。空白卡片不改系统剪贴板，序号没变时仍能复制卡片。
    if at_copy != 0 { return sequence() == at_copy; }
    if expected.is_empty() { return !holds_files() && read_text().is_none_or(|t| t.trim().is_empty()); }
    let Ok(mut clip) = arboard::Clipboard::new() else { return false };
    if clip.get().file_list().is_ok_and(|files| files.iter().any(|f| f.is_file())) {
        return false;
    }
    if image_available(&mut clip) {
        return false;
    }
    clip.get_text().ok().as_deref() == Some(expected)
}

/// 和 arboard 在 Windows 上读取的两种格式一致。界面线程只查格式，解码留给命令线程。
#[cfg(windows)]
fn image_available(_: &mut arboard::Clipboard) -> bool {
    use windows_sys::Win32::System::DataExchange::{IsClipboardFormatAvailable, RegisterClipboardFormatW};
    const CF_DIBV5: u32 = 17;
    static PNG: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    // SAFETY: 提供静态、空字符结尾的格式名。只查询格式号，不接管系统剪贴板里的任何数据。
    unsafe {
        let png = *PNG.get_or_init(|| RegisterClipboardFormatW(windows_sys::core::w!("PNG")));
        (png != 0 && IsClipboardFormatAvailable(png) != 0) || IsClipboardFormatAvailable(CF_DIBV5) != 0
    }
}

#[cfg(not(windows))]
fn image_available(clip: &mut arboard::Clipboard) -> bool { clip.get_image().is_ok() }

/// 文件列表里能放上白板的（图片、音视频）。
fn media_of(files: Vec<PathBuf>) -> Vec<PathBuf> {
    files.into_iter().filter(|f| f.file_name().and_then(|n| Media::of(&n.to_string_lossy())).is_some()).collect()
}

/// 剪贴板里有没有图片或可放的媒体文件：聚焦看按下 Ctrl+V 时问一次，有就只贴它们、丢掉 egui 同时贴出来的文字那份（浏览器复制的图常带一份文字）。
pub fn holds_media() -> bool {
    let Ok(mut clip) = arboard::Clipboard::new() else { return false };
    match clip.get().file_list() {
        Ok(files) => !media_of(files).is_empty(),
        Err(_) => image_available(&mut clip),
    }
}

/// 剪贴板里有没有任意本地文件（PDF/MD/文档/媒体）或截图图片：速记小窗按下 Ctrl+V 时问一次。
pub fn holds_files() -> bool {
    let Ok(mut clip) = arboard::Clipboard::new() else { return false };
    match clip.get().file_list() {
        Ok(files) if files.iter().any(|f| f.is_file()) => true,
        _ => image_available(&mut clip),
    }
}

/// 剪贴板里白板能收的内容：文件列表 / 截图图片、或一段文字 / 链接；什么都没有是 Empty。
pub enum BoardPaste {
    Files(Vec<PathBuf>),
    Text { title: String, body: String },
    Empty,
}

fn import_image(store: &dyn Store, vault: &Path, img: arboard::ImageData<'_>) -> Result<PathBuf, String> {
    let rgba = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned()).ok_or("剪贴板里的图片数据不完整")?;
    let mut png = Vec::new();
    rgba.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let name = format!("粘贴 {}.png", chrono::Local::now().format("%Y-%m-%d %H%M"));
    let name = store.import_file(Import::Bytes { name: &name, data: &png }).map_err(|e| e.to_string())?;
    Ok(vault.join(FILES_DIR).join(name))
}

/// 把剪贴板里的纯文本 / URL 拆成 `(title, body)`；空白返回 None。
pub fn parse_pasted_text(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains('\n')
        && !trimmed.chars().any(char::is_whitespace)
        && (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
    {
        let without_scheme = trimmed.strip_prefix("https://").or_else(|| trimmed.strip_prefix("http://")).unwrap_or(trimmed);
        let no_query = without_scheme.split(['?', '#']).next().unwrap_or(without_scheme);
        let (host, path) = no_query.split_once('/').unwrap_or((no_query, ""));
        let host = host.strip_prefix("www.").unwrap_or(host);
        let last = path.split('/').filter(|s| !s.is_empty()).next_back();
        let title = match last {
            Some(seg) => format!("{host}/{seg}"),
            None => host.to_string(),
        };
        return Some((title, format!("<{trimmed}>\n")));
    }
    let (title, body) = kb_scene::content::split_pasted_prose(trimmed);
    Some((title.to_owned(), body.to_owned()))
}

/// 速记窗粘贴：剪贴板里任意存在的本地文件（PDF / MD / 文档 / 图片等）或截图图片（vault：知识库根目录）。
pub fn take(store: &dyn Store, vault: &Path) -> Result<Vec<PathBuf>, String> {
    let mut clip = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    if let Ok(files) = clip.get().file_list() {
        let existing: Vec<PathBuf> = files.into_iter().filter(|f| f.is_file()).collect();
        if !existing.is_empty() {
            return Ok(existing);
        }
    }
    let Ok(img) = clip.get_image() else { return Ok(Vec::new()) };
    Ok(vec![import_image(store, vault, img)?])
}

/// 白板 Ctrl+V：文件列表（含 PDF / EPUB / Markdown / 图片等磁盘文件）或剪贴板图片走 Files，否则文本 / 链接走 Text。
pub fn take_board(store: &dyn Store, vault: &Path) -> Result<BoardPaste, String> {
    let mut clip = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    if let Ok(files) = clip.get().file_list() {
        let existing: Vec<PathBuf> = files.into_iter().filter(|f| f.is_file()).collect();
        if !existing.is_empty() {
            return Ok(BoardPaste::Files(existing));
        }
    }
    if let Ok(img) = clip.get_image() {
        return Ok(BoardPaste::Files(vec![import_image(store, vault, img)?]));
    }
    if let Ok(raw) = clip.get_text()
        && let Some((title, body)) = parse_pasted_text(&raw)
    {
        return Ok(BoardPaste::Text { title, body });
    }
    Ok(BoardPaste::Empty)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_prose_keeps_its_first_line_while_headings_stay_separate() {
        let s = "从电子文档复制过来的一整段文字会在这里\r\n断开，但原文需要保留。";
        let (title, body) = parse_pasted_text(s).unwrap();
        assert_eq!(title, s.lines().next().unwrap());
        assert_eq!(body, s);
        assert_eq!(parse_pasted_text("## 使用空行标明段落之间的边界\n第一段").unwrap(),
                   ("使用空行标明段落之间的边界".into(), "第一段".into()));
        assert_eq!(parse_pasted_text("分行写下的标题\n\n正文内容").unwrap(),
                   ("分行写下的标题".into(), "正文内容".into()));
    }

    #[test]
    fn parse_pasted_text_handles_short_multiline_long_and_url() {
        assert_eq!(parse_pasted_text("   \n\t "), None);
        assert_eq!(parse_pasted_text("  记住买牛奶  "), Some(("记住买牛奶".into(), String::new())));
        assert_eq!(
            parse_pasted_text("## 文章标题\n第一段摘录\n第二段摘录"),
            Some(("文章标题".into(), "第一段摘录\n第二段摘录".into()))
        );
        assert_eq!(
            parse_pasted_text("https://www.github.com/rust-lang/rust?tab=readme#top"),
            Some(("github.com/rust".into(), "<https://www.github.com/rust-lang/rust?tab=readme#top>\n".into()))
        );
        assert_eq!(
            parse_pasted_text("https://example.com/"),
            Some(("example.com".into(), "<https://example.com/>\n".into()))
        );
        let long = "First sentence here. And this continues into a much longer single paragraph with many words.";
        let (t, b) = parse_pasted_text(long).unwrap();
        assert_eq!(t, "First sentence here.");
        assert_eq!(b, long);
    }
}

// 复制和粘贴按命令队列顺序执行，立即按 Ctrl+V 也会等前一次编码结束。
pub type ImageStamp = std::sync::Arc<std::sync::OnceLock<u64>>;

/// 在用户按下复制时取号。PDF 裁图会异步返回，完成的次序可能与按键次序不同。
#[derive(Clone, Copy)]
pub struct ImageIntent {
    order: u64,
    before: u64,
}

impl ImageIntent {
    pub fn begin() -> Self {
        Self { order: crate::ops::next_tag(), before: sequence() }
    }
}

/// 只认当前命令线程亲手写入的那一版。外部复制和程序内复制文本都会使它失效。
#[derive(Default)]
pub struct ImageWriter {
    last: Option<(u64, u64)>,
}

#[cfg(windows)]
pub fn sequence() -> u64 {
    // SAFETY: 只读取当前窗口站的剪贴板序号，无参数和资源所有权。
    unsafe { windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber() as u64 }
}

#[cfg(not(windows))]
pub fn sequence() -> u64 { 0 }

#[cfg(not(windows))]
fn signature(img: &arboard::ImageData<'_>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (img.width, img.height, &img.bytes).hash(&mut h);
    h.finish()
}

pub fn same_photo(stamp: &ImageStamp) -> bool {
    let Some(&saved) = stamp.get() else { return false };
    #[cfg(windows)]
    { saved != 0 && sequence() == saved }
    #[cfg(not(windows))]
    { arboard::Clipboard::new().and_then(|mut c| c.get_image()).is_ok_and(|i| signature(&i) == saved) }
}

fn photo_pixels(root: &Path, path: &str) -> Result<arboard::ImageData<'static>, String> {
    let file = root.join(path).canonicalize().map_err(|_| "找不到图片文件")?;
    if !file.starts_with(root.canonicalize().map_err(|_| "无法打开知识库")?) || !file.is_file() {
        return Err("图片不在知识库内".into());
    }
    let img = image::ImageReader::open(file).map_err(|e| e.to_string())?
        .with_guessed_format().map_err(|e| e.to_string())?
        .decode().map_err(|_| "图片损坏或格式不支持")?.into_rgba8();
    Ok(pixels(img))
}

fn pixels(img: image::RgbaImage) -> arboard::ImageData<'static> {
    arboard::ImageData {
        width: img.width() as usize, height: img.height() as usize, bytes: img.into_raw().into(),
    }
}

impl ImageWriter {
    pub fn copy_photo(&mut self, root: &Path, path: &str, stamp: &ImageStamp, intent: ImageIntent) -> Result<bool, String> {
        self.write_image(photo_pixels(root, path)?, stamp, intent)
    }

    pub fn copy_crop(&mut self, png: &[u8], intent: ImageIntent) -> Result<bool, String> {
        let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).map_err(|e| e.to_string())?;
        self.write_image(pixels(img.into_rgba8()), &ImageStamp::default(), intent)
    }

    fn write_image(&mut self, img: arboard::ImageData<'_>, stamp: &ImageStamp, intent: ImageIntent) -> Result<bool, String> {
        // 晚到的旧裁图不覆盖后一次复制，也不弹出提示。
        if self.last.is_some_and(|(order, _)| order >= intent.order) { return Ok(false); }
        let mut clip = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        for i in 0..10 {
            let current = sequence();
            if current != intent.before && !self.last.is_some_and(|(_, saved)| saved != 0 && current == saved) {
                return Err("剪贴板内容已更新".into());
            }
            match clip.set_image(arboard::ImageData {
                width: img.width, height: img.height, bytes: img.bytes.as_ref().into(),
            }) {
                Ok(()) => {
                    let written = sequence();
                    self.last = Some((intent.order, written));
                    #[cfg(windows)]
                    let key = written;
                    #[cfg(not(windows))]
                    let key = signature(&img);
                    let _ = stamp.set(key);
                    return Ok(true);
                }
                Err(arboard::Error::ClipboardOccupied) if i < 9 => thread::sleep(Duration::from_millis(10)),
                Err(e) => return Err(e.to_string()),
            }
        }
        unreachable!()
    }
}

#[cfg(test)]
mod copy_tests {
    use super::*;

    #[test]
    fn photo_copy_preserves_alpha_size_and_rejects_missing_files() {
        let root = std::env::temp_dir().join(format!("sprout-copy-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("截图 1.png");
        let rgba = vec![255, 0, 15, 128, 0, 255, 123, 255];
        image::RgbaImage::from_raw(2, 1, rgba.clone()).unwrap().save(&file).unwrap();
        let data = photo_pixels(&root, "截图 1.png").unwrap();
        assert_eq!((data.width, data.height), (2, 1));
        assert_eq!(data.bytes.as_ref(), rgba.as_slice());
        std::fs::remove_file(file).unwrap();
        assert!(photo_pixels(&root, "截图 1.png").is_err());
        assert!(!same_photo(&ImageStamp::default()));
        std::fs::remove_dir(root).unwrap();
    }
}

#[cfg(all(test, windows))]
#[path = "paste_station_tests.rs"]
mod station_tests;
