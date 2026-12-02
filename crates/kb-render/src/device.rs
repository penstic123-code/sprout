//! wgpu 实例和无窗口设备。只开 Vulkan 和 DX12（plan.md 第 1 节、实验 8.1）：
//! wgpu 的"全部后端"默认值会顺带初始化 OpenGL，在 AMD 780M 核显上直接崩溃。
//! Vulkan 优先（同一块显卡两个后端都有时 wgpu 先列 Vulkan）：DX12 下 vello 的着色器要用 FXC 编译，
//! 每次启动约 8 秒；Vulkan 交给驱动编译，驱动自己有磁盘缓存，第二次起不到 1 秒。
//! 静态链接 DXC（wgpu 的 static-dxc）要在编译时从 GitHub 下载预编译库，不走 crates.io，所以不用。
//! 设环境变量 WGPU_BACKEND=dx12 可以换回。

/// macOS 只有 Metal（Vulkan / DX12 都不存在）；Windows 照旧 Vulkan 优先、DX12 备用。
fn default_backends() -> wgpu::Backends {
    if cfg!(target_os = "macos") { wgpu::Backends::METAL } else { wgpu::Backends::VULKAN | wgpu::Backends::DX12 }
}

pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        display: None,
        backends: wgpu::Backends::from_env().unwrap_or(default_backends()),
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        memory_budget_thresholds: Default::default(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
    })
}

/// 有两块显卡时用独显：没设 WGPU_POWER_PREF 就设成 high（窗口的 vello 和 `headless` 都按这个环境变量选卡）。
/// 这台机器上默认会选 AMD 780M 核显：帧慢一倍，最小化 / 改大小后取下一帧还要卡约 2 秒；RTX 5060 两样都没有。
/// 进程开头、起任何线程之前调（改环境变量只在单线程时安全）。
pub fn prefer_discrete() {
    if std::env::var_os("WGPU_POWER_PREF").is_none() {
        // SAFETY：main 第一行调，此时还没有别的线程读写环境变量。
        unsafe { std::env::set_var("WGPU_POWER_PREF", "high") };
    }
}

/// 离屏截图、基准用的设备，不开窗口。选显卡和窗口（vello 的 RenderContext）同一条规则：
/// `wgpu::util::initialize_adapter_from_env_or_default` 认 WGPU_ADAPTER_NAME、WGPU_POWER_PREF，
/// 否则 bench 量的显卡和窗口用的不是同一块，环境变量也不生效。选中的显卡打印一行，量数时知道是哪块。
pub fn headless() -> Result<(wgpu::Device, wgpu::Queue), String> {
    let adapter = pollster::block_on(wgpu::util::initialize_adapter_from_env_or_default(&instance(), None)).map_err(|e| format!("没有可用显卡：{e}"))?;
    let info = adapter.get_info();
    eprintln!("显卡：{}（{:?}）", info.name, info.backend);
    pollster::block_on(adapter.request_device(&Default::default())).map_err(|e| format!("建设备失败：{e}"))
}
