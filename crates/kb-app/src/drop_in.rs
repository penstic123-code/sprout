//! 文件放上白板（界面这一半；认文件、拼命令在命令线程上，attach_files.rs）：工具条「附件」钮选来的、从资源管理器拖进来的
//! （winit `DroppedFile`）、粘贴回来的（ops.rs `Reply::Pasted`），都走这一个入口。
//! 落在鼠标处（按钮选来的落在白板正中），鼠标在框里就进那个框（canvas.rs `drop_target`）；几个文件往右依次排开（命令线程排，ops.rs）。
//! 支持直接放上当前白板：
//! - 图片 / 音频 / 视频 → 照片 / 录音 / 视频卡（`attach`）；
//! - CSV / TSV → 可编辑表格组件（`update_sheet`）；
//! - Markdown / TXT → 和批量导入同一套内容处理（kb-import），摆在鼠标处；
//! - PDF 及其他附件 → 复制进 `files/` 并生成带链接的卡片（PDF 为 `source`），直接落在当前白板。
//! 拖进来的是文件夹、或有别的盖层页盖着白板时，整批走收集盒批量导入：先清点、让用户确认（`Request::Scan`）。

use std::{path::{Path, PathBuf}, sync::Arc};

use kb_domain::media::Media;
use kb_scene::fit;
use kb_theme::Theme;

use crate::{board_page::BoardPage, ops::Request, overlays::Overlay, page::{Cx, Opens}};

/// 这批文件松手后是导入收集盒（真）还是直接放到当前白板上（假）。
/// 有别的页盖着白板、里面包含文件夹、或有 `.json`（可能是 ChatGPT / Claude 导出的对话，认内容是导入扫描的事）时整批导入收集盒；否则（单个或多个具体文件对着白板）直接放上当前白板。
pub fn imports(files: &[PathBuf], covered: bool) -> bool {
    covered || files.iter().any(|f| f.is_dir() || f.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")))
}

/// 这批文件是否全部为可直接导入书架的电子书（`.pdf` / `.epub`，且不含文件夹）。
pub fn is_all_books(files: &[PathBuf]) -> bool {
    !files.is_empty()
        && files.iter().all(|f| {
            !f.is_dir()
                && f.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("pdf") || e.eq_ignore_ascii_case("epub"))
        })
}

/// 一个媒体文件放上白板时的实例尺寸（世界单位）：只定宽，高跟内容（kb-scene fit.rs：图按自己的比例整张放下）。
/// 图片的宽按它自己的像素（夹在 [photo] drop 里，默认就看得清）；别的按皮肤的宽。
pub fn size(theme: &Theme, file: &Path, m: Media) -> [f64; 2] {
    let name = file.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let px = (m == Media::Image).then(|| image::image_dimensions(file).inspect_err(|e| eprintln!("读不出 {name} 的尺寸：{e}")).ok()).flatten();
    let w = px.map_or_else(|| fit::width(theme, m.kind()), |(w, _)| fit::drop_width(theme, w));
    [w, kb_domain::instance::AUTO_H]
}

impl BoardPage {
    /// 把这些文件放到当前白板（鼠标处或白板正中）；聚焦看开着时图片插进那张卡。
    pub fn drop_files(&mut self, cx: &mut Cx, files: Vec<PathBuf>, at_cursor: bool) {
        if files.is_empty() {
            return;
        }
        let at = cx.live.as_deref().and_then(|l| l.cursor).filter(|_| at_cursor).map(|p| [p[0] as f32, p[1] as f32]);
        if self.float_windows.insert(files.clone(), at) {
            return;
        }
        if self.overlays.read.is_open() && !self.overlays.read.zen() && is_all_books(&files) {
            cx.out.send(Request::Import(files));
            return;
        }
        if imports(&files, self.covers()) {
            cx.out.send(Request::Scan(files));
            cx.open = Some(Opens::Inbox);
            return;
        }
        let area = self.board_area(cx);
        let into = if at_cursor { Self::drop_target(cx, &Default::default()) } else { None };
        let Some(l) = cx.live.as_deref() else { return };
        let screen = l.cursor.filter(|_| at_cursor).unwrap_or([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]);
        let at = l.stage.view.to_world(screen);
        let here = l.stage.camera.here();
        cx.out.send(Request::Attach { files, at, here, into: into.or(here), theme: Arc::new(cx.theme.clone()) });
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::is_all_books;

    #[test]
    fn is_all_books_checks_extensions_and_non_empty() {
        assert!(!is_all_books(&[]));
        assert!(is_all_books(&[PathBuf::from("book.pdf")]));
        assert!(is_all_books(&[PathBuf::from("a.epub"), PathBuf::from("B.EPUB"), PathBuf::from("c.PDF")]));
        assert!(!is_all_books(&[PathBuf::from("a.epub"), PathBuf::from("cover.png")]));
        assert!(!is_all_books(&[PathBuf::from("notes.md")]));
        assert!(!is_all_books(&[std::env::temp_dir()]));
    }
}
