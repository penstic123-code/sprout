//! 系统全局速记快捷键监听（Windows 走 Win32 `RegisterHotKey` + `GetMessageW` 专用消息线程 `kb-hotkey`；
//! 非 Windows 提供同名占位接口，保持跨平台编译干净）。
//! 支持在设置页动态更换热键或关闭（空串），注册冲突时通过回调温和提示而不崩进程。

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HotkeyEvent {
    /// 用户按下了全局速记热键。
    Pressed,
    /// 注册失败（例如组合键已被系统或别的软件占用）。
    Conflict(String),
}

/// 解析形如 `"Alt+Space"`、`"Ctrl+Shift+N"` 的热键文本，返回 `(modifiers, vk)`。
/// 空串返回 `Ok(None)`（关闭全局热键）。
pub fn parse_chord(spec: &str) -> Result<Option<(u32, u32)>, String> {
    let spec = spec.trim();
    if spec.is_empty() {
        return Ok(None);
    }
    let mut mods: u32 = 0;
    let mut key: Option<u32> = None;
    for part in spec.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "alt" => mods |= MOD_ALT,
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            "win" | "super" | "cmd" => mods |= MOD_WIN,
            k => {
                if key.is_some() {
                    return Err(format!("不认识组合键：{spec}"));
                }
                key = Some(parse_vk(k).ok_or_else(|| format!("不认识按键：{part}"))?);
            }
        }
    }
    let vk = key.ok_or_else(|| format!("快捷键缺少主按键：{spec}"))?;
    if mods == 0 {
        return Err(format!("全局快捷键至少要带一个修饰键：{spec}"));
    }
    Ok(Some((mods | MOD_NOREPEAT, vk)))
}

/// 设置页在写入前试注册。组合键不可用时，先前的有效绑定继续工作。
pub fn check_change(current: &str, spec: &str) -> Result<(), String> {
    let new = parse_chord(spec)?;
    if new.is_none() || parse_chord(current).ok() == Some(new) { return Ok(()); }
    #[cfg(windows)]
    if let Some((mods, vk)) = new {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
        const CHECK_ID: i32 = 0x3d21;
        // SAFETY: 空句柄绑定调用线程。成功后立即释放临时注册，不影响速记监听线程。
        unsafe {
            if RegisterHotKey(std::ptr::null_mut(), CHECK_ID, mods, vk) == 0 {
                return Err(registration_error(spec));
            }
            UnregisterHotKey(std::ptr::null_mut(), CHECK_ID);
        }
    }
    Ok(())
}

#[cfg(windows)]
fn registration_error(spec: &str) -> String {
    match std::io::Error::last_os_error().raw_os_error() {
        Some(1409) => format!("{spec} 已被占用，请换一个速记快捷键"),
        _ => format!("无法启用 {spec}，请换一个速记快捷键"),
    }
}

const MOD_ALT: u32 = 0x0001;
const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_WIN: u32 = 0x0008;
const MOD_NOREPEAT: u32 = 0x4000;

fn parse_vk(k: &str) -> Option<u32> {
    match k {
        "space" => Some(0x20),
        "enter" | "return" => Some(0x0D),
        "tab" => Some(0x09),
        " grave" | "backquote" | "`" => Some(0xC0),
        _ if k.len() == 1 => {
            let b = k.as_bytes()[0];
            match b {
                b'a'..=b'z' => Some(u32::from(b.to_ascii_uppercase())),
                b'0'..=b'9' => Some(u32::from(b)),
                _ => None,
            }
        }
        _ if k.starts_with('f') => {
            let n: u32 = k[1..].parse().ok()?;
            (1..=12).contains(&n).then_some(0x70 + n - 1)
        }
        _ => None,
    }
}

#[cfg(windows)]
mod imp {
    use std::{
        sync::{Arc, Mutex, mpsc},
        thread,
    };

    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetMessageW, MSG, PeekMessageW, PM_NOREMOVE, PostThreadMessageW, WM_APP, WM_HOTKEY, WM_QUIT,
    };

    use super::{HotkeyEvent, parse_chord};

    const HOTKEY_ID: i32 = 1;
    const MSG_REBIND: u32 = WM_APP + 1;

    pub struct Listener {
        tid: u32,
        current: String,
        next: Arc<Mutex<String>>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl Listener {
        pub fn start(initial: &str, on_event: impl Fn(HotkeyEvent) + Send + 'static) -> Self {
            let next = Arc::new(Mutex::new(initial.to_string()));
            let shared = next.clone();
            let (ready_tx, ready_rx) = mpsc::channel();
            let handle = thread::Builder::new()
                .name("kb-hotkey".into())
                .spawn(move || unsafe {
                    let mut msg: MSG = std::mem::zeroed();
                    // 先建好这条线程的 Win32 消息队列，主线程随后发 PostThreadMessageW 才不会丢。
                    PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    let tid = GetCurrentThreadId();
                    // 换键时先注册新键，再释放旧键。即使在设置检查后发生抢占也不会丢失原来的快捷键。
                    let mut bound: Option<(i32, u32, u32)> = None;
                    let apply = |spec: &str, bound: &mut Option<(i32, u32, u32)>| {
                        let chord = match parse_chord(spec) {
                            Ok(c) => c,
                            Err(e) => return Some(e),
                        };
                        if bound.map(|(_, mods, vk)| (mods, vk)) == chord { return None; }
                        let next = if let Some((mods, vk)) = chord {
                            let id = if bound.is_some_and(|(id, _, _)| id == HOTKEY_ID) { HOTKEY_ID + 1 } else { HOTKEY_ID };
                            if RegisterHotKey(std::ptr::null_mut(), id, mods, vk) == 0 {
                                return Some(super::registration_error(spec));
                            }
                            Some((id, mods, vk))
                        } else { None };
                        if let Some((old, _, _)) = std::mem::replace(bound, next) {
                            UnregisterHotKey(std::ptr::null_mut(), old);
                        }
                        None
                    };

                    let first = shared.lock().unwrap().clone();
                    let error = apply(&first, &mut bound);
                    let _ = ready_tx.send(tid);
                    if let Some(err) = error {
                        on_event(HotkeyEvent::Conflict(err));
                    }

                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        if msg.message == WM_HOTKEY && bound.is_some_and(|(id, _, _)| msg.wParam as i32 == id) {
                            on_event(HotkeyEvent::Pressed);
                        } else if msg.message == MSG_REBIND {
                            let spec = shared.lock().unwrap().clone();
                            if let Some(err) = apply(&spec, &mut bound) {
                                on_event(HotkeyEvent::Conflict(err));
                            }
                        }
                    }

                    if let Some((id, _, _)) = bound {
                        UnregisterHotKey(std::ptr::null_mut(), id);
                    }
                })
                .ok();
            let tid = ready_rx.recv().unwrap_or(0);
            Self { tid, current: initial.to_string(), next, handle }
        }

        pub fn rebind(&mut self, spec: &str) {
            if self.current == spec {
                return;
            }
            self.current = spec.to_string();
            *self.next.lock().unwrap() = self.current.clone();
            if self.tid != 0 {
                unsafe {
                    PostThreadMessageW(self.tid, MSG_REBIND, 0, 0);
                }
            }
        }
    }

    /// 显式单跑，短暂注册真实快捷键。只向测试线程投递通知，不模拟全局按键。
    #[test]
    #[ignore = "needs a Windows desktop with the default Sprout shortcut available"]
    fn windows_quick_shortcut_survives_conflict_and_releases_on_shutdown() {
        use std::time::Duration;
        let normal = crate::settings::Look::load(None).unwrap().quick_hotkey;
        assert_eq!(normal, "Ctrl+Alt+N");
        let (tx, rx) = mpsc::channel();
        let mut hot = Listener::start(&normal, move |e| { let _ = tx.send(e); });
        assert!(hot.tid != 0 && rx.try_recv().is_err());
        assert!(super::check_change("", &normal).is_err(), "真实注册应能挡住二次注册");
        let occupied = "Ctrl+Alt+Shift+F9";
        let guard = Listener::start(occupied, |_| {});
        hot.rebind(occupied);
        assert!(matches!(rx.recv_timeout(Duration::from_secs(2)), Ok(HotkeyEvent::Conflict(_))));
        assert!(super::check_change("", &normal).is_err(), "冲突后原键仍应有效");
        // SAFETY: 只投递到本测试拥有的消息队列。
        assert_ne!(unsafe { PostThreadMessageW(hot.tid, WM_HOTKEY, HOTKEY_ID as usize, 0) }, 0);
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok(HotkeyEvent::Pressed));
        drop(guard);
        drop(hot);
        assert!(super::check_change("", &normal).is_ok());
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            if self.tid != 0 {
                unsafe {
                    PostThreadMessageW(self.tid, WM_QUIT, 0, 0);
                }
            }
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::HotkeyEvent;

    pub struct Listener {
        current: String,
    }

    impl Listener {
        pub fn start(initial: &str, _on_event: impl Fn(HotkeyEvent) + Send + 'static) -> Self {
            Self { current: initial.to_string() }
        }

        pub fn rebind(&mut self, spec: &str) {
            self.current = spec.to_string();
        }
    }
}

pub use imp::Listener;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_hotkey_chords() {
        assert_eq!(parse_chord("").unwrap(), None);
        assert_eq!(parse_chord("Ctrl+Alt+N").unwrap(), Some((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'N'))));
        assert!(check_change("Ctrl+Alt+N", "Alt + Ctrl + n").is_ok());
        assert!(check_change("Alt+Space", "").is_ok());
        assert!(check_change("Ctrl+Alt+N", "space").is_err());
        assert_eq!(parse_chord("Alt+Space").unwrap(), Some((MOD_ALT | MOD_NOREPEAT, 0x20)));
        assert_eq!(parse_chord("Ctrl+Shift+N").unwrap(), Some((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, u32::from(b'N'))));
        assert_eq!(parse_chord("Ctrl+Alt+S").unwrap(), Some((MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, u32::from(b'S'))));
        assert!(parse_chord("Space").is_err());
        assert!(parse_chord("Alt+UnknownKey").is_err());
    }
}
