//! Windows 命名管道：只收本机（PIPE_REJECT_REMOTE_CLIENTS），只许当前用户（DACL 里只有当前用户的 SID）；
//! 建管道带 FILE_FLAG_FIRST_PIPE_INSTANCE，别人先占了这个名字就建不成（请求不会交给冒名的服务端）；
//! 客户端带 SECURITY_IDENTIFICATION，服务端不能拿客户端的身份去做事。

use std::{
    fs::{File, OpenOptions},
    io,
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::Path,
    ptr,
    sync::mpsc,
    thread,
};

use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, LocalFree, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE},
    Security::{
        Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    },
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION},
    System::{
        IO::CancelIoEx,
        Pipes::{ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_REJECT_REMOTE_CLIENTS},
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

use super::{read_frame, ReadWrite, CREATE_TRIES, READ_TIMEOUT, RETRY};

impl ReadWrite for &File {
    fn read_frame_timed(&mut self) -> io::Result<serde_json::Value> {
        let handle = self.as_raw_handle() as usize;
        let (done, wait) = mpsc::channel::<()>();
        thread::scope(|s| {
            s.spawn(move || {
                if wait.recv_timeout(READ_TIMEOUT) == Err(mpsc::RecvTimeoutError::Timeout) {
                    // SAFETY：管道在 scope 结束前一直开着；取消这个句柄上挂着的同步读，读那边得到错误返回。
                    unsafe { CancelIoEx(handle as HANDLE, ptr::null()) };
                }
            });
            let r = read_frame(&**self);
            drop(done);
            r
        })
    }
}

/// 一个库的管道名：知识库文件夹的规范路径（小写，Windows 路径不分大小写）取 fnv64。同一个库不管怎么写路径都是同一个名字。
pub(super) fn name(vault: &Path) -> io::Result<String> {
    let full = std::fs::canonicalize(vault)?;
    Ok(format!(r"\\.\pipe\knowledge-engine-{:016x}", kb_domain::fnv64(&full.to_string_lossy().to_lowercase())))
}

pub(super) fn connect(name: &str) -> io::Result<Option<File>> {
    loop {
        match OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(name) {
            Ok(f) => return Ok(Some(f)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => thread::sleep(RETRY),
            Err(e) => return Err(e),
        }
    }
}

/// 服务端：一个管道实例。丢掉它 = 关管道。
pub(super) struct Server(File);

impl Server {
    pub fn create(name: &str) -> io::Result<Server> {
        create(name).map(Server)
    }

    /// 等一个客户端连上；连上就把这条连接交给 `serve`，再断开（实例留给下一个）。返回有没有客户端连上。
    pub fn accept(&self, serve: impl FnOnce(&mut dyn ReadWrite)) -> bool {
        let h = self.0.as_raw_handle() as HANDLE;
        // SAFETY：h 是 self 持有的有效管道句柄；同步模式，不传 OVERLAPPED。
        let connected = unsafe { ConnectNamedPipe(h, ptr::null_mut()) } != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
        if connected {
            serve(&mut &self.0);
            // 写完要 flush（FlushFileBuffers 等对方读走），不然一断开对方就读不到回信。
            let _ = self.0.sync_all();
            // SAFETY：同上；断开这个客户端，实例留给下一个。
            unsafe { DisconnectNamedPipe(h) };
        }
        connected
    }
}

/// 建管道的唯一实例。上一个主人的管道还没关完时 FIRST_PIPE_INSTANCE 会失败，稍等再试。
fn create(name: &str) -> io::Result<File> {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let sd = user_only()?;
    let sa = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: 0 };
    let mut tries = 1;
    loop {
        // SAFETY：wide 以 0 结尾；sa 和它指的安全描述符在这次调用期间都活着。字节模式、阻塞、一个实例。
        let h = unsafe { CreateNamedPipeW(wide.as_ptr(), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_REJECT_REMOTE_CLIENTS, 1, 0, 0, 0, &sa) };
        if h != INVALID_HANDLE_VALUE {
            // SAFETY：刚建成的句柄归这个 File，关管道就是 drop 它。
            return Ok(unsafe { File::from_raw_handle(h as _) });
        }
        if tries >= CREATE_TRIES {
            return Err(io::Error::last_os_error());
        }
        tries += 1;
        thread::sleep(RETRY);
    }
}

/// 只许当前用户的安全描述符（SDDL `D:P(A;;GA;;;<当前用户 SID>)`）。丢掉时 LocalFree。
struct Sd(PSECURITY_DESCRIPTOR);

impl Drop for Sd {
    fn drop(&mut self) {
        // SAFETY：由 ConvertStringSecurityDescriptorToSecurityDescriptorW 分配。
        unsafe { LocalFree(self.0) };
    }
}

fn user_only() -> io::Result<Sd> {
    let sddl: Vec<u16> = format!("D:P(A;;GA;;;{})", user_sid()?).encode_utf16().chain([0]).collect();
    let mut sd: PSECURITY_DESCRIPTOR = ptr::null_mut();
    // SAFETY：sddl 以 0 结尾；sd 由系统分配，交给 Sd 释放。
    if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, ptr::null_mut()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Sd(sd))
}

/// 当前进程用户的 SID 文字（S-1-5-21-…）。
fn user_sid() -> io::Result<String> {
    let mut token: HANDLE = ptr::null_mut();
    // SAFETY：GetCurrentProcess 是伪句柄，不用关；token 用完关掉。
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut len = 0u32;
    // SAFETY：第一次只问长度（必然报缓冲区太小），第二次按长度取；缓冲区按 u64 对齐，放得下 TOKEN_USER。
    unsafe { GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    let ok = unsafe { GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) };
    unsafe { CloseHandle(token) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY：上面取成功，buf 开头就是 TOKEN_USER，里面的 SID 指针指向 buf 内部（buf 还活着）。
    let user = unsafe { &*(buf.as_ptr() as *const TOKEN_USER) };
    let mut text = ptr::null_mut();
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY：系统给的以 0 结尾的宽字符串，读完 LocalFree。
    Ok(unsafe {
        let n = (0..).take_while(|&i| *text.add(i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        s
    })
}
