//! Knowledge Engine 程序入口。P1：一块装着 2000 个假节点的白板。
//!
//!   kb-app                    打开窗口（滚轮缩放、拖动平移、悬停）
//!   kb-app --close 5          5 秒后自动关
//!   kb-app --shots <目录>     不开窗口，把几个缩放级别、两种窗口尺寸画成 PNG
//!   kb-app --theme <文件>     用户主题文件（默认是程序旁边的 theme.toml）

mod fake;
mod shots;
mod surface;
mod themes;
mod window;

fn arg(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn main() {
    let files = themes::Files::new(arg("--theme").map(Into::into));
    let snap = fake::snapshot();
    match arg("--shots") {
        Some(dir) => shots::run(&snap, &files, dir.as_ref()),
        None => window::run(snap, files, arg("--close").and_then(|s| s.parse().ok())),
    }
}
