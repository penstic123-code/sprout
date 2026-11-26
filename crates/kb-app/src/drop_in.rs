//! 文件放上白板：从资源管理器拖进来（winit `DroppedFile`），或粘贴回来的文件（ops.rs `Reply::Pasted`），都走这一个入口。
//! 落在鼠标处，鼠标在框里就进那个框（和拖卡进框同一个判断，canvas.rs `drop_target`）；几个文件往右依次排开（命令线程排，ops.rs）。
//! 每个文件的实例尺寸由 `size` 定，在命令线程上调（读文件头是磁盘活，不落在界面线程上；ops.rs `attach_steps`）：
//! 照片 `image::image_dimensions` 只读文件头得出画面比例，宽取皮肤默认、高用 kb-scene `fit::height` 算，
//! 和画的时候同一份量法（design/canvas-objects.md「数据」实例尺寸）；音视频（和读不出文件头的图）用皮肤卡片级的默认大小。
//! 每个文件都有尺寸，往右排开时才不会叠在一起。
//! 松手后去哪（`imports`）：别的页盖着白板、或里面有不能放上白板的文件（Markdown、PDF、文件夹……）就整批导入收集盒（ops.rs `Request::Import`，
//! 并切到收集盒页看进度）；沉浸编辑页开着时图片插进那张纸；其余（全是图片、音视频，对着白板）才落在鼠标处。
//! 拖着文件悬在窗口上时的蒙层（drop_overlay.rs）按同一个判断出。

use std::{path::{Path, PathBuf}, sync::Arc};

use kb_domain::media::{self, Media};
use kb_scene::fit;
use kb_theme::{Lod, Theme};

use crate::{board_page::BoardPage, ops::Request, page::{Cx, Opens, Page}};

/// 这批文件松手后是导入收集盒（真）还是落在白板上（假）。covered：有别的页盖着白板。
pub fn imports(files: &[PathBuf], covered: bool) -> bool {
    covered || files.iter().any(|f| f.file_name().and_then(|n| Media::of(&n.to_string_lossy())).is_none())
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
    /// 把这些文件放到鼠标处（鼠标不在窗口里就放在白板露出来的正中间）。不是图片、音视频的文件跳过。
    /// 沉浸编辑页开着时图片插进那张纸（page_view.rs `insert`）：拖进来的落在鼠标处，粘贴来的（at_cursor 为假）落在光标处。
    pub fn drop_files(&mut self, cx: &mut Cx, files: Vec<PathBuf>, at_cursor: bool) {
        if self.page.zen() {
            let at = cx.live.as_deref().and_then(|l| l.cursor).filter(|_| at_cursor).map(|p| [p[0] as f32, p[1] as f32]);
            return self.page.insert(files, at);
        }
        if imports(&files, self.covers()) {
            cx.out.send(Request::Import(files));
            return self.show_inbox(cx);
        }
        let area = self.board_area(cx);
        let into = Self::drop_target(cx, &Default::default());
        let Some(l) = cx.live.as_deref() else { return };
        let files: Vec<_> = files.into_iter().filter_map(|f| {
            let m = Media::of(&f.file_name()?.to_string_lossy())?;
            Some((f, m))
        }).collect();
        if files.is_empty() {
            return;
        }
        let at = l.stage.view.to_world(l.cursor.unwrap_or([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]));
        let here = l.stage.camera.here();
        // 量尺寸要主题：带一份过去（放文件很少，复制一份不贵）。
        cx.out.send(Request::Attach { files, at, here, into: into.or(here), theme: Arc::new(cx.theme.clone()) });
    }
    /// 导入开始了：切到收集盒页（进度行在那里），导航亮它。
    fn show_inbox(&mut self, cx: &mut Cx) {
        self.open(Opens::Inbox);
        if let Some(row) = cx.nav.rows.iter().position(|r| matches!(r.opens, Opens::Inbox)) {
            cx.nav.current = row;
        }
    }
}
