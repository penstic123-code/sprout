//! 文件放上白板：从资源管理器拖进来（winit `DroppedFile`），或粘贴回来的文件（ops.rs `Reply::Pasted`），都走这一个入口。
//! 落在鼠标处，鼠标在框里就进那个框（和拖卡进框同一个判断，canvas.rs `drop_target`）；几个文件往右依次排开（命令线程排，ops.rs）。
//! 照片的尺寸在这里定：`image::image_dimensions` 只读文件头得出画面比例，宽取皮肤默认、高用 kb-scene `fit::height` 算，
//! 和画的时候同一份量法（design/canvas-objects.md「数据」实例尺寸）。音视频读不出比例，用皮肤默认大小。

use std::path::PathBuf;

use kb_domain::media::{self, Media};
use kb_scene::fit;
use kb_theme::Theme;

use crate::{board_page::BoardPage, ops::Request, page::Cx};

/// 一个文件放上白板时的实例尺寸；不是图片、或文件头读不出来就是 None（皮肤默认）。
fn size(theme: &Theme, file: &std::path::Path) -> Option<[f64; 2]> {
    let name = file.file_name()?.to_string_lossy();
    let m = Media::of(&name).filter(|m| *m == Media::Image)?;
    let (w, h) = image::image_dimensions(file).inspect_err(|e| eprintln!("读不出 {name} 的尺寸：{e}")).ok()?;
    let kind = m.kind();
    let width = fit::width(theme, kind);
    let stem = file.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default();
    Some([width, fit::height(theme, kind, &stem, &media::line(&name, ""), width, Some(w as f64 / h.max(1) as f64))])
}

impl BoardPage {
    /// 把这些文件放到鼠标处（鼠标不在窗口里就放在白板露出来的正中间）。不是图片、音视频的文件跳过。
    pub fn drop_files(&mut self, cx: &mut Cx, files: Vec<PathBuf>) {
        let area = self.board_area(cx);
        let into = Self::drop_target(cx, &Default::default());
        let Some(l) = cx.live.as_deref() else { return };
        let files: Vec<_> = files.into_iter().filter(|f| f.file_name().and_then(|n| Media::of(&n.to_string_lossy())).is_some()).map(|f| {
            let s = size(cx.theme, &f);
            (f, s)
        }).collect();
        if files.is_empty() {
            return;
        }
        let at = l.stage.view.to_world(l.cursor.unwrap_or([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]));
        let here = l.stage.camera.here();
        cx.out.send(Request::Attach { files, at, here, into: into.or(here) });
    }
}
