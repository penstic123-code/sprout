//! 系统"减少动态效果"开关：Windows 的"显示动画"设置（设置 > 辅助功能 > 视觉效果 > 动画效果）。
//! 平台调用只放在这里；window.rs 每帧读一次传给白板和各块 kb-ui（所有时长按 0 处理），用户中途切换也生效。

/// 系统要求减少动态效果就返回 true；读不到或不是 Windows 时是 false。
/// 每 2 秒查一次系统设置，避免每帧都走 Win32 系统调用。
#[cfg(windows)]
pub fn reduced() -> bool {
    use std::{
        sync::Mutex,
        time::{Duration, Instant},
    };
    #[link(name = "user32")]
    unsafe extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, pv: *mut core::ffi::c_void, win_ini: u32) -> i32;
    }
    const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
    static CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let now = Instant::now();
    if let Ok(guard) = CACHE.lock()
        && let Some((at, val)) = *guard
        && now.duration_since(at) < Duration::from_secs(2)
    {
        return val;
    }
    let mut animate: i32 = 1;
    // SAFETY: pv 指向一个 BOOL（i32），SPI_GETCLIENTAREAANIMATION 只往里写这么多。
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut animate as *mut i32).cast(), 0) };
    let val = ok != 0 && animate == 0;
    if let Ok(mut guard) = CACHE.lock() {
        *guard = Some((now, val));
    }
    val
}

#[cfg(not(windows))]
pub fn reduced() -> bool {
    false
}
