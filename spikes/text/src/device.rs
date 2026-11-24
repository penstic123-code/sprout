//! 无窗口的 wgpu 设备（只用 DX12，和正式程序一致）。8.3 全程离屏，不弹窗口。

pub fn new() -> (wgpu::Device, wgpu::Queue) {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        display: None,
        backends: wgpu::Backends::DX12,
        flags: wgpu::InstanceFlags::from_build_config(),
        memory_budget_thresholds: Default::default(),
        backend_options: Default::default(),
    });
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).expect("没有可用显卡");
    pollster::block_on(adapter.request_device(&Default::default())).expect("建设备失败")
}
