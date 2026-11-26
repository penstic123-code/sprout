//! 系统的选文件 / 文件夹框（rfd）：对话框会一直等到用户选完，所以在自己的线程上开，界面线程每帧用 `take` 收结果、不等它。
//! `Pick<T>` 是通用的一份（收集盒的"导入"选文件、设置页导出选文件夹用它）；`ImagePick` 是它的选图片版：
//! 沉浸新纸的图片钮（page_view.rs）和白板工具条的图片钮（toolbar.rs → board_page）共用。

use std::{path::PathBuf, sync::mpsc};

use kb_domain::media;

/// 开着一个选框，等它的结果。
pub struct Pick<T>(Option<mpsc::Receiver<T>>);

impl<T> Default for Pick<T> {
    fn default() -> Self {
        Pick(None)
    }
}

impl<T: Send + 'static> Pick<T> {
    /// 在新线程上开框（ask 里调 rfd）；已经开着就不再开。
    pub fn start(&mut self, ask: impl FnOnce() -> T + Send + 'static) {
        if self.0.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || _ = tx.send(ask()));
        self.0 = Some(rx);
    }

    /// 选完了就交出结果，框关上。
    pub fn take(&mut self) -> Option<T> {
        let v = self.0.as_ref()?.try_recv().ok()?;
        self.0 = None;
        Some(v)
    }
}

#[derive(Default)]
pub struct ImagePick(Pick<Vec<PathBuf>>);

impl ImagePick {
    /// 开选图片框；已经开着就不再开。
    pub fn open(&mut self) {
        self.0.start(|| rfd::FileDialog::new().add_filter("", media::IMAGES).pick_files().unwrap_or_default());
    }

    /// 选完了就交出选中的文件（取消是空的），框关上。
    pub fn take(&mut self) -> Option<Vec<PathBuf>> {
        self.0.take()
    }
}
