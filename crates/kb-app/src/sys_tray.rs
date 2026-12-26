//! 系统托盘驻留（Windows 走 Win32 `Shell_NotifyIconW` + 隐藏消息窗专用线程 `kb-tray`；
//! 非 Windows 提供同名占位接口，保持跨平台编译干净）。
//! 左键单击/双击托盘图标或点菜单「打开 Sprout」唤起主窗口；点「速记」切换独立速记小窗；点「退出」真正退出进程并移除托盘图标。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// 左键单击/双击托盘图标或点菜单「打开 Sprout」。
    ShowMain,
    /// 点托盘菜单「速记」。
    QuickMemo,
    /// 点托盘菜单「退出」。
    Quit,
}

#[cfg(windows)]
mod imp {
    use std::{
        cell::{Cell, RefCell},
        ffi::OsStr,
        os::windows::ffi::OsStrExt,
        sync::mpsc,
        thread,
    };

    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        DispatchMessageW, GetCursorPos, GetMessageW, IDI_APPLICATION, LoadIconW, MF_SEPARATOR,
        MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
        SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
        TrackPopupMenu, TranslateMessage, UnregisterClassW, WM_APP, WM_CONTEXTMENU, WM_DESTROY,
        WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
    };

    use super::TrayEvent;

    const WM_TRAY: u32 = WM_APP + 1;
    const WM_TRAY_QUIT: u32 = WM_APP + 2;
    const TRAY_ID: u32 = 1;
    const CMD_OPEN: usize = 1;
    const CMD_QUICK: usize = 2;
    const CMD_QUIT: usize = 3;

    type TrayCallback = Box<dyn Fn(TrayEvent)>;

    thread_local! {
        static CALLBACK: RefCell<Option<TrayCallback>> = const { RefCell::new(None) };
        static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
        static TRAY_NID: RefCell<Option<NOTIFYICONDATAW>> = const { RefCell::new(None) };
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn emit(ev: TrayEvent) {
        CALLBACK.with(|cb| {
            if let Some(f) = cb.borrow().as_ref() {
                f(ev);
            }
        });
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_TRAY => {
                    let ev = (lparam as u32) & 0xFFFF;
                    match ev {
                        WM_LBUTTONUP | WM_LBUTTONDBLCLK => emit(TrayEvent::ShowMain),
                        WM_RBUTTONUP | WM_CONTEXTMENU => {
                            let hmenu = CreatePopupMenu();
                            if !hmenu.is_null() {
                                let open = wide("打开 Sprout");
                                let quick = wide("速记");
                                let quit = wide("退出");
                                AppendMenuW(hmenu, MF_STRING, CMD_OPEN, open.as_ptr());
                                AppendMenuW(hmenu, MF_STRING, CMD_QUICK, quick.as_ptr());
                                AppendMenuW(hmenu, MF_SEPARATOR, 0, std::ptr::null());
                                AppendMenuW(hmenu, MF_STRING, CMD_QUIT, quit.as_ptr());
                                let mut pt: POINT = std::mem::zeroed();
                                GetCursorPos(&mut pt);
                                SetForegroundWindow(hwnd);
                                let cmd = TrackPopupMenu(
                                    hmenu,
                                    TPM_BOTTOMALIGN | TPM_LEFTALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                                    pt.x,
                                    pt.y,
                                    0,
                                    hwnd,
                                    std::ptr::null(),
                                );
                                // MSDN 托盘菜单规矩：TrackPopupMenu 返回后补发一条 WM_NULL，确保点菜单外能干净收起。
                                PostMessageW(hwnd, WM_NULL, 0, 0);
                                DestroyMenu(hmenu);
                                match cmd as usize {
                                    CMD_OPEN => emit(TrayEvent::ShowMain),
                                    CMD_QUICK => emit(TrayEvent::QuickMemo),
                                    CMD_QUIT => emit(TrayEvent::Quit),
                                    _ => {}
                                }
                            }
                        }
                        _ => {}
                    }
                    0
                }
                WM_TRAY_QUIT => {
                    DestroyWindow(hwnd);
                    0
                }
                WM_DESTROY => {
                    PostQuitMessage(0);
                    0
                }
                _ => {
                    let tc = TASKBAR_CREATED.with(|c| c.get());
                    if tc != 0 && msg == tc {
                        TRAY_NID.with(|cell| {
                            if let Some(nid) = cell.borrow().as_ref() {
                                Shell_NotifyIconW(NIM_ADD, nid);
                            }
                        });
                    }
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                }
            }
        }
    }

    pub struct SysTray {
        hwnd: isize,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl SysTray {
        pub fn start(on_event: impl Fn(TrayEvent) + Send + 'static) -> Option<Self> {
            let (ready_tx, ready_rx) = mpsc::channel();
            let handle = thread::Builder::new()
                .name("kb-tray".into())
                .spawn(move || unsafe {
                    let hinst = GetModuleHandleW(std::ptr::null());
                    let class_name = wide("SproutTrayHidden");
                    let title = wide("Sprout");
                    let mut wc: WNDCLASSW = std::mem::zeroed();
                    wc.lpfnWndProc = Some(wndproc);
                    wc.hInstance = hinst;
                    wc.lpszClassName = class_name.as_ptr();
                    RegisterClassW(&wc);

                    let hwnd = CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        title.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        hinst,
                        std::ptr::null(),
                    );
                    if hwnd.is_null() {
                        UnregisterClassW(class_name.as_ptr(), hinst);
                        let _ = ready_tx.send(0isize);
                        return;
                    }

                    // 取 winresource 写进 exe 的主图标（ID 1），取不到再退回系统默认图标。
                    let mut hicon = LoadIconW(hinst, 1usize as *const u16);
                    if hicon.is_null() {
                        hicon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
                    }

                    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
                    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                    nid.hWnd = hwnd;
                    nid.uID = TRAY_ID;
                    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
                    nid.uCallbackMessage = WM_TRAY;
                    nid.hIcon = hicon;
                    let tip = wide("Sprout");
                    let n = tip.len().min(nid.szTip.len());
                    nid.szTip[..n].copy_from_slice(&tip[..n]);

                    if Shell_NotifyIconW(NIM_ADD, &nid) == 0 {
                        DestroyWindow(hwnd);
                        UnregisterClassW(class_name.as_ptr(), hinst);
                        let _ = ready_tx.send(0isize);
                        return;
                    }

                    let taskbar_msg = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
                    TASKBAR_CREATED.with(|c| c.set(taskbar_msg));
                    TRAY_NID.with(|cell| *cell.borrow_mut() = Some(nid));
                    CALLBACK.with(|cb| *cb.borrow_mut() = Some(Box::new(on_event)));
                    let _ = ready_tx.send(hwnd as isize);

                    let mut msg: MSG = std::mem::zeroed();
                    while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    Shell_NotifyIconW(NIM_DELETE, &nid);
                    TRAY_NID.with(|cell| *cell.borrow_mut() = None);
                    TASKBAR_CREATED.with(|c| c.set(0));
                    CALLBACK.with(|cb| *cb.borrow_mut() = None);
                    UnregisterClassW(class_name.as_ptr(), hinst);
                })
                .ok()?;

            let hwnd = ready_rx.recv().unwrap_or(0);
            if hwnd == 0 {
                let _ = handle.join();
                return None;
            }
            Some(Self { hwnd, handle: Some(handle) })
        }
    }

    impl Drop for SysTray {
        fn drop(&mut self) {
            if self.hwnd != 0 {
                unsafe {
                    PostMessageW(self.hwnd as HWND, WM_TRAY_QUIT, 0, 0);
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
    use super::TrayEvent;

    pub struct SysTray;

    impl SysTray {
        pub fn start(_on_event: impl Fn(TrayEvent) + Send + 'static) -> Option<Self> {
            None
        }
    }
}

pub use imp::SysTray;
