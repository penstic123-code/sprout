//! 系统的选图片框（rfd）：对话框会一直等到用户选完，所以在自己的线程上开，界面线程每帧用 `take` 收结果、不等它。
//! 沉浸新纸的图片钮（page_view.rs）和白板工具条的图片钮（toolbar.rs → board_page）共用这一份。

use std::{path::PathBuf, sync::mpsc};

use kb_domain::media;

#[derive(Default)]
pub struct ImagePick(Option<mpsc::Receiver<Vec<PathBuf>>>);

impl ImagePick {
    /// 开选文件框；已经开着就不再开。
    pub fn open(&mut self) {
        if self.0.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let files = rfd::FileDialog::new().add_filter("", media::IMAGES).pick_files().unwrap_or_default();
            let _ = tx.send(files);
        });
        self.0 = Some(rx);
    }

    /// 选完了就交出选中的文件（取消是空的），框关上。
    pub fn take(&mut self) -> Option<Vec<PathBuf>> {
        let files = self.0.as_ref()?.try_recv().ok()?;
        self.0 = None;
        Some(files)
    }
}
