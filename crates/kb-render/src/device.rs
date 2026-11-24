//! wgpu 实例和无窗口设备。只开 DX12（plan.md 第 1 节、实验 8.1）：
//! wgpu 的"全部后端"默认值会顺带初始化 OpenGL，在 AMD 780M 核显上直接崩溃。
//! 设环境变量 WGPU_BACKEND=vulkan 可以换。

pub fn instance() -> wgpu::Instance {
    wgpu::Instance::new(wgpu::InstanceDescriptor {
        display: None,
        backends: wgpu::Backends::from_env().unwrap_or(wgpu::Backends::DX12),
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
