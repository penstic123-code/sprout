//! 系统的选文件 / 文件夹框（rfd）：对话框会一直等到用户选完，所以在自己的线程上开，界面线程每帧用 `take` 收结果、不等它。
//! `Pick<T>` 是通用的一份（收集盒的"导入"选文件、设置页导出选文件夹用它）；`ImagePick` 是它的选图片版：
//! 沉浸新纸的图片钮（page_view.rs）和白板工具条的图片钮（toolbar.rs → board_page）共用。

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
};

use kb_domain::media;
use rfd::FileDialog;
use winit::window::Window;

/// 主窗口：所有选框共用的"父窗口"和"选完叫醒它"的那一个来源（surface.rs 建窗口时放进来）。
/// 没有父窗口，Windows 上框可能开在主窗口后面、看起来像没反应；选完也没人叫醒事件循环，结果要等下一次输入才被收走。
/// 放成一处全局，是因为选框从五六个页面各自发起，逐层传窗口会穿透所有调用方。
static HOST: Mutex<Option<Arc<Window>>> = Mutex::new(None);

pub fn set_host(window: Arc<Window>) {
    *HOST.lock().unwrap() = Some(window);
}

fn host() -> Option<Arc<Window>> {
    HOST.lock().unwrap().clone()
}

/// 开着一个选框，等它的结果。
pub struct Pick<T>(Option<mpsc::Receiver<T>>);

impl<T> Default for Pick<T> {
    fn default() -> Self {
        Pick(None)
    }
}

impl<T: Send + 'static> Pick<T> {
    /// 在新线程上开框（ask 拿到已经挂好主窗口的 `FileDialog`，自己加过滤、选文件还是文件夹）；已经开着就不再开。
    /// 选完叫醒主窗口重画一帧，界面才及时 `take` 到结果。
    pub fn start(&mut self, ask: impl FnOnce(FileDialog) -> T + Send + 'static) {
        if self.0.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let host = host();
            let dialog = host.as_deref().map_or_else(FileDialog::new, |w| FileDialog::new().set_parent(w));
            _ = tx.send(ask(dialog));
            if let Some(w) = host {
                w.request_redraw();
            }
        });
        self.0 = Some(rx);
    }

    /// 选完了就交出结果，框关上。
    pub fn take(&mut self) -> Option<T> {
        match self.0.as_ref()?.try_recv() {
            Ok(v) => {
                self.0 = None;
                Some(v)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            // 线程没交结果就没了（选框里 panic）：放开，否则这个槽永远显示"开着"、再也点不开。
            Err(mpsc::TryRecvError::Disconnected) => {
                self.0 = None;
                None
            }
        }
    }
}

#[derive(Default)]
pub struct ImagePick(Pick<Vec<PathBuf>>);

impl ImagePick {
    /// 开选附件框（图片、音频、视频）；已经开着就不再开。
    pub fn open_media(&mut self) {
        self.0.start(|d| {
            d.add_filter(
                "图片 / 音频 / 视频",
                &[
                    "png", "jpg", "jpeg", "gif", "webp", "bmp", "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus",
                    "mp4", "mov", "m4v", "webm", "mkv", "avi",
                ],
            )
            .add_filter("图片", media::IMAGES)
            .add_filter("音频", &["mp3", "m4a", "aac", "wav", "flac", "ogg", "opus"])
            .add_filter("视频", &["mp4", "mov", "m4v", "webm", "mkv", "avi"])
            .pick_files()
            .unwrap_or_default()
        });
    }

    /// 选完了就交出选中的文件（取消是空的），框关上。
    pub fn take(&mut self) -> Option<Vec<PathBuf>> {
        self.0.take()
    }
}

/// 白板工具条「附件」钮的选文件框：支持图片、音视频、Markdown、PDF、CSV 表格以及任意文件。
#[derive(Default)]
pub struct FilePick(Pick<Vec<PathBuf>>);

impl FilePick {
    pub fn open(&mut self) {
        self.0.start(pick_common_files);
    }

    /// 独立副窗口（如全局速记小窗）开选文件框：挂在它自己的窗口上、选完叫醒它自己，不把底下的主窗口顺带拉到前台。
    pub fn open_for(&mut self, parent: Arc<Window>) {
        if self.0.0.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let dialog = FileDialog::new().set_parent(parent.as_ref());
            _ = tx.send(pick_common_files(dialog));
            parent.request_redraw();
        });
        self.0.0 = Some(rx);
    }

    pub fn take(&mut self) -> Option<Vec<PathBuf>> {
        self.0.take()
    }
}

fn pick_common_files(d: FileDialog) -> Vec<PathBuf> {
    d.add_filter(
        "常用附件（图片 / 音视频 / 文档 / 表格）",
        &[
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "mp3", "m4a", "aac", "wav", "flac", "ogg", "opus",
            "mp4", "mov", "m4v", "webm", "mkv", "avi", "md", "markdown", "txt", "pdf", "csv", "tsv",
        ],
    )
    .add_filter("图片", media::IMAGES)
    .add_filter("音频 / 视频", &["mp3", "m4a", "aac", "wav", "flac", "ogg", "opus", "mp4", "mov", "m4v", "webm", "mkv", "avi"])
    .add_filter("Markdown / PDF / CSV 表格", &["md", "markdown", "txt", "pdf", "csv", "tsv"])
    .add_filter("所有文件", &["*"])
    .pick_files()
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dead_picker_thread_frees_the_slot() {
        let mut pick = Pick::<u8>::default();
        pick.start(|_| panic!("选框里出错"));
        let start = std::time::Instant::now();
        while pick.0.is_some() && start.elapsed().as_secs() < 5 {
            assert!(pick.take().is_none());
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(pick.0.is_none(), "线程没了，槽要放开");
    }
}
