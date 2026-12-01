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

use kb_domain::media::{self, Media};
use kb_scene::fit;
use kb_theme::{Lod, Theme};

use crate::{board_page::BoardPage, ops::Request, page::{Cx, Opens}};

/// 这批文件松手后是导入收集盒（真）还是直接放到当前白板上（假）。
/// 有别的页盖着白板、里面包含文件夹、或有 `.json`（可能是 ChatGPT / Claude 导出的对话，认内容是导入扫描的事）时整批导入收集盒；否则（单个或多个具体文件对着白板）直接放上当前白板。
pub fn imports(files: &[PathBuf], covered: bool) -> bool {
    covered || files.iter().any(|f| f.is_dir() || f.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")))
}

/// 一个媒体文件放上白板时的实例尺寸（世界单位）。
pub fn size(theme: &Theme, file: &Path, m: Media) -> [f64; 2] {
    let kind = m.kind();
    let name = file.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let aspect = (m == Media::Image).then(|| image::image_dimensions(file).inspect_err(|e| eprintln!("读不出 {name} 的尺寸：{e}")).ok()).flatten();
    match aspect {
        Some((w, h)) => {
            let width = fit::width(theme, kind);
            let stem = file.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default();
            [width, fit::height(theme, kind, &stem, &media::line(&name, ""), width, Some(w as f64 / h.max(1) as f64))]
        }
        None => theme.look(Lod::Card, kind, &[], None, None, &[]).style.size.map(f64::from),
    }
}

impl BoardPage {
    /// 把这些文件放到当前白板（鼠标处或白板正中）；沉浸编辑页开着时图片插进那张纸。
    pub fn drop_files(&mut self, cx: &mut Cx, files: Vec<PathBuf>, at_cursor: bool) {
        if files.is_empty() {
            return;
        }
        if self.page.zen() {
            let at = cx.live.as_deref().and_then(|l| l.cursor).filter(|_| at_cursor).map(|p| [p[0] as f32, p[1] as f32]);
            return self.page.insert(files, at);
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
