//! 程序的名字：窗口标题和左上角的字标只从这里取（安装包、Mac 的 Info.plist 各自写同一个名字）。

/// 程序名（窗口标题、安装后的快捷方式）。
pub const NAME: &str = "Sprout";
/// 左上角芽旁边的字标。
pub const WORDMARK: &str = "sprout.";
/// "文档"文件夹里教程库和自己的库的名字（library.rs）。
pub const TUTORIAL: &str = "Sprout 教程库";
pub const OWN: &str = NAME;

/// 窗口图标（任务栏、Alt+Tab）：assets/icon/sprout-64.png（scripts/make-icon.py 生成）。Mac 用 .app 里的图标，窗口图标不起作用。
pub fn window_icon() -> Option<winit::window::Icon> {
    let img = image::load_from_memory(include_bytes!("../../../assets/icon/sprout-64.png")).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    winit::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}
