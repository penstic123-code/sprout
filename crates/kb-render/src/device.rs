//! wgpu 实例和无窗口设备。只开 Vulkan 和 DX12（plan.md 第 1 节、实验 8.1）：
//! wgpu 的"全部后端"默认值会顺带初始化 OpenGL，在 AMD 780M 核显上直接崩溃。
//! Vulkan 优先（同一块显卡两个后端都有时 wgpu 先列 Vulkan）：DX12 下 vello 的着色器要用 FXC 编译，
//! 每次启动约 8 秒；Vulkan 交给驱动编译，驱动自己有磁盘缓存，第二次起不到 1 秒。
//! 静态链接 DXC（wgpu 的 static-dxc）要在编译时从 GitHub 下载预编译库，不走 crates.io，所以不用。
//! 设环境变量 WGPU_BACKEND=dx12 可以换回。

pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        display: None,
        backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::VULKAN | wgpu::Backends::DX12),
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        memory_budget_thresholds: Default::default(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
    })
}

/// 离屏截图用的设备，不开窗口。
pub fn headless() -> (wgpu::Device, wgpu::Queue) {
    let adapter = pollster::block_on(instance().request_adapter(&Default::default())).expect("没有可用显卡");
    pollster::block_on(adapter.request_device(&Default::default())).expect("建设备失败")
}
