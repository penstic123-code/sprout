//! 粘贴（Ctrl+V）读剪贴板：在命令线程上调（读剪贴板、编 PNG、复制文件都可能慢，不卡界面）。
//! 剪贴板里是文件列表就交出其中的图片、音视频；是图片数据就编成 PNG，经 `Store::import_file` 放进 files/，
//! 名字 `粘贴 <日期 时分>.png`（design/canvas-objects.md「数据」）。交出的是磁盘上的路径，之后和拖进来的文件走同一条路
//! （界面量尺寸、发 attach；attach 再导入同名同内容的文件时复用那份，不会多一份）。

use std::{io::Cursor, path::{Path, PathBuf}};

use kb_domain::{Import, Store, media::{FILES_DIR, Media}};

/// 文件列表里能放上白板的（图片、音视频）。
fn media_of(files: Vec<PathBuf>) -> Vec<PathBuf> {
    files.into_iter().filter(|f| f.file_name().and_then(|n| Media::of(&n.to_string_lossy())).is_some()).collect()
}

/// 剪贴板里有没有图片或可放的文件：编辑页按下 Ctrl+V 时问一次，有就只贴它们、丢掉 egui 同时贴出来的文字那份（浏览器复制的图常带一份文字）。
pub fn holds_media() -> bool {
    let Ok(mut clip) = arboard::Clipboard::new() else { return false };
    match clip.get().file_list() {
        Ok(files) => !media_of(files).is_empty(),
        Err(_) => clip.get_image().is_ok(),
    }
}

/// 剪贴板里能放上白板的文件（vault：知识库根目录）。剪贴板里什么也没有、或不是这两种，就是空的。
pub fn take(store: &dyn Store, vault: &Path) -> Result<Vec<PathBuf>, String> {
    let mut clip = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    if let Ok(files) = clip.get().file_list() {
        return Ok(media_of(files));
    }
    let Ok(img) = clip.get_image() else { return Ok(Vec::new()) };
    let rgba = image::RgbaImage::from_raw(img.width as u32, img.height as u32, img.bytes.into_owned()).ok_or("剪贴板里的图片数据不完整")?;
    let mut png = Vec::new();
    rgba.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    let name = format!("粘贴 {}.png", chrono::Local::now().format("%Y-%m-%d %H%M"));
    let name = store.import_file(Import::Bytes { name: &name, data: &png }).map_err(|e| e.to_string())?;
    Ok(vec![vault.join(FILES_DIR).join(name)])
}
