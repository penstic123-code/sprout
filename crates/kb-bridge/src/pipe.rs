//! 本机命名管道：一条连接只问一句（一帧 JSON 进、一帧 JSON 出），问完就断。
//! 为什么一问一断：连接不过夜，主人让出或关掉时手上没有挂着的别人的连接，管道一关就真没了，下一个主人能马上建同名管道；
//! 连一次只要几微秒，命令本身（写盘）比它慢得多。
//! 服务端只开一个实例、一条线程顺序服务：主人这边的命令本来就排成一队（写入线程 / 命令线程），并行收进来也是排队。
//! 安全：只收本机（PIPE_REJECT_REMOTE_CLIENTS），只许当前用户（DACL 里只有当前用户的 SID），不开网络端口；
//! 建管道带 FILE_FLAG_FIRST_PIPE_INSTANCE，别人先占了这个名字就建不成（请求不会交给冒名的服务端）；
//! 客户端带 SECURITY_IDENTIFICATION，服务端不能拿客户端的身份去做事。

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::Path,
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use serde_json::Value;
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

/// 一帧最长（字节）：命令参数和结果都是文字，几 MB 已经很大。
const MAX_FRAME: usize = 16 << 20;
/// 服务端等一帧写完最多这么久。
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// 管道正忙（另一个客户端正在问）、或上一个主人的管道还没关完时，等这么久再试。
const RETRY: Duration = Duration::from_millis(5);
/// 新主人建管道时，上一个主人的管道可能还在关（崩溃时系统收句柄的先后不定）：最多再试这么多次（× RETRY）。
const CREATE_TRIES: u32 = 200;

/// 一个库的管道名：知识库文件夹的规范路径（小写，Windows 路径不分大小写）取 fnv64。同一个库不管怎么写路径都是同一个名字。
pub fn name(vault: &Path) -> io::Result<String> {
    let full = std::fs::canonicalize(vault)?;
    Ok(format!(r"\\.\pipe\knowledge-engine-{:016x}", kb_domain::fnv64(&full.to_string_lossy().to_lowercase())))
}

/// 问一句：连上、写一帧、读一帧、断开。没有服务端回 `Ok(None)`。
pub fn ask(name: &str, msg: &Value) -> io::Result<Option<Value>> {
    let Some(mut f) = connect(name)? else { return Ok(None) };
    write_frame(&mut f, msg)?;
    read_frame(&mut f).map(Some)
}

/// 有没有服务端：连一下就断（服务端读不出一帧，当没这次连接）。
pub fn exists(name: &str) -> io::Result<bool> {
    connect(name).map(|f| f.is_some())
}

fn connect(name: &str) -> io::Result<Option<File>> {
    loop {
        match OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(name) {
            Ok(f) => return Ok(Some(f)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => thread::sleep(RETRY),
            Err(e) => return Err(e),
        }
    }
}

/// 一帧 = 4 字节小端长度 + JSON。
fn write_frame(mut f: impl Write, v: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(v)?;
    f.write_all(&(bytes.len() as u32).to_le_bytes())?;
    f.write_all(&bytes)
}

fn read_frame(mut f: impl Read) -> io::Result<Value> {
    let mut len = [0u8; 4];
    f.read_exact(&mut len)?;
    // 长度先于内容到：不设上限的话，一个坏客户端写个 4GB 的长度就能让服务线程去分配。
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "帧太长"));
    }
    let mut buf = vec![0u8; len];
    f.read_exact(&mut buf)?;
    Ok(serde_json::from_slice(&buf)?)
}

/// 服务端读一帧：连上了却不写（或写一半挂着）的客户端会让唯一的服务线程永远卡在读里，超时就取消这次读（当没这次连接）。
fn read_frame_timed(pipe: &File) -> io::Result<Value> {
    let handle = pipe.as_raw_handle() as usize;
    let (done, wait) = mpsc::channel::<()>();
    thread::scope(|s| {
        s.spawn(move || {
            if wait.recv_timeout(READ_TIMEOUT) == Err(mpsc::RecvTimeoutError::Timeout) {
                // SAFETY：pipe 在 scope 结束前一直开着；取消这个句柄上挂着的同步读，读那边得到错误返回。
                unsafe { CancelIoEx(handle as HANDLE, ptr::null()) };
            }
        });
        let r = read_frame(pipe);
        drop(done);
        r
    })
}

/// 服务端。丢掉它 = 关管道（等服务线程退出）；`detach` 让线程自己跑到 handler 说停为止。
pub struct Listener {
    name: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// 开管道。handler 收一帧回一帧，第二个值 true = 回完这句就关管道、线程退出（让出知识库时）；
/// 关掉之后在服务线程上调 `on_stop`：这时管道已经没了，调用方再放开知识库，下一个主人拿到锁时就能建同名管道。
pub fn listen(name: &str, mut handler: impl FnMut(Value) -> (Value, bool) + Send + 'static, on_stop: impl FnOnce() + Send + 'static) -> io::Result<Listener> {
    let pipe = create(name)?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = thread::Builder::new().name("kb-bridge".into()).spawn(move || {
        let h = pipe.as_raw_handle() as HANDLE;
        loop {
            // SAFETY：h 是 pipe 持有的有效管道句柄；同步模式，不传 OVERLAPPED。
            let connected = unsafe { ConnectNamedPipe(h, ptr::null_mut()) } != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
            if flag.load(Ordering::Acquire) {
                break;
            }
            let mut last = false;
            if connected {
                // 读不出一帧（对方没写完就走了，或是关管道时叫醒用的空连接）就当没这次连接。
                if let Ok(msg) = read_frame_timed(&pipe) {
                    let (reply, quit) = handler(msg);
                    last = quit;
                    // 写完要 flush（FlushFileBuffers 等对方读走），不然一断开对方就读不到回信。
                    let _ = write_frame(&pipe, &reply).and_then(|_| pipe.sync_all());
                }
                // SAFETY：同上；断开这个客户端，实例留给下一个。
                unsafe { DisconnectNamedPipe(h) };
            }
            if last {
                break;
            }
        }
        drop(pipe);
        on_stop();
    })?;
    Ok(Listener { name: name.into(), stop, thread: Some(thread) })
}

impl Listener {
    /// 不再由谁来关它：服务线程跑到 handler 说停，或者进程退出。
    pub fn detach(mut self) {
        self.thread.take();
    }
}

impl Drop for Listener {
    /// 立停止标志，再自己连一下把卡在 ConnectNamedPipe 里的服务线程叫醒，等它关掉管道。
    fn drop(&mut self) {
        let Some(t) = self.thread.take() else { return };
        self.stop.store(true, Ordering::Release);
        let _ = connect(&self.name);
        let _ = t.join();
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
