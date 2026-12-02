//! 本机管道：一条连接只问一句（一帧 JSON 进、一帧 JSON 出），问完就断。
//! 为什么一问一断：连接不过夜，主人让出或关掉时手上没有挂着的别人的连接，管道一关就真没了，下一个主人能马上建同名管道；
//! 连一次只要几微秒，命令本身（写盘）比它慢得多。
//! 服务端只开一个实例、一条线程顺序服务：主人这边的命令本来就排成一队（写入线程 / 命令线程），并行收进来也是排队。
//! 安全：只收本机、只许当前用户、不开网络端口、别人先占了名字就建不成；各平台的做法在 `pipe/windows.rs`（命名管道）和
//! `pipe/unix.rs`（Unix 套接字），这里只管一帧一问一答和服务线程。

use std::{
    io::{self, Read, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use serde_json::Value;

#[cfg(unix)]
#[path = "pipe/unix.rs"]
mod sys;
#[cfg(windows)]
#[path = "pipe/windows.rs"]
mod sys;

/// 一条连接的两头都是"能读能写的东西"，各平台的流类型不同；服务端读一帧要带超时，超时的做法也各平台不同（`sys` 里实现）。
trait ReadWrite: Read + Write {
    /// 服务端读一帧：连上了却不写（或写一半挂着）的客户端会让唯一的服务线程永远卡在读里，超时就放弃这次读（当没这次连接）。
    fn read_frame_timed(&mut self) -> io::Result<Value>;
}

/// 一帧最长（字节）：命令参数和结果都是文字，几 MB 已经很大。
const MAX_FRAME: usize = 16 << 20;
/// 服务端等一帧写完最多这么久。
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// 管道正忙（另一个客户端正在问）、或上一个主人的管道还没关完时，等这么久再试。
const RETRY: Duration = Duration::from_millis(5);
/// 新主人建管道时，上一个主人的管道可能还在关（崩溃时系统收句柄的先后不定）：最多再试这么多次（× RETRY）。
const CREATE_TRIES: u32 = 200;

/// 一个库的管道名（Windows 是管道名，别处是套接字路径）。同一个库不管怎么写路径都是同一个名字。
pub fn name(vault: &Path) -> io::Result<String> {
    sys::name(vault)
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

fn connect(name: &str) -> io::Result<Option<impl Read + Write>> {
    sys::connect(name)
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

/// 服务端。丢掉它 = 关管道（等服务线程退出）；`detach` 让线程自己跑到 handler 说停为止。
pub struct Listener {
    name: String,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

/// 开管道。handler 收一帧回一帧，第二个值 true = 回完这句就关管道、线程退出（让出知识库时）；
/// 关掉之后在服务线程上调 `on_stop`：这时管道已经没了，调用方再放开知识库，下一个主人拿到锁时就能建同名管道。
pub fn listen(name: &str, mut handler: impl FnMut(Value) -> (Value, bool) + Send + 'static, on_stop: impl FnOnce() + Send + 'static) -> io::Result<Listener> {
    let server = sys::Server::create(name)?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = thread::Builder::new().name("kb-bridge".into()).spawn(move || {
        loop {
            let mut last = false;
            let connected = server.accept(|conn| {
                // 读不出一帧（对方没写完就走了，或是关管道时叫醒用的空连接）就当没这次连接。
                if let Ok(msg) = conn.read_frame_timed() {
                    let (reply, quit) = handler(msg);
                    last = quit;
                    let _ = write_frame(&mut *conn, &reply);
                }
            });
            // 停止标志在叫醒的那次连接之后看；叫醒用的空连接读不出帧，handler 没跑过。
            if flag.load(Ordering::Acquire) || (connected && last) {
                break;
            }
        }
        drop(server);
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
