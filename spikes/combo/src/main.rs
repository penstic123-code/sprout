//! 用法：
//!   combo                    手动操作（拖动平移、滚轮缩放、改窗口大小）
//!   combo --auto 600         自动跑 600 帧，打印帧率和校验错误数，存截图后退出
//!   combo --auto 600 --novsync   测最高帧率（配合 --release）
//! 后端：设环境变量 WGPU_BACKEND=dx12 或 vulkan。

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let auto = args.iter().position(|a| a == "--auto").and_then(|i| args.get(i + 1)?.parse().ok());
    let backend = std::env::var("WGPU_BACKEND").unwrap_or_else(|_| "default".into());
    combo::run(combo::Options {
        auto,
        vsync: !args.iter().any(|a| a == "--novsync"),
        overlay: None,
        shot: auto.map(|_| combo::readback::out_dir().join(format!("8.1-{backend}.png"))),
    });
}
