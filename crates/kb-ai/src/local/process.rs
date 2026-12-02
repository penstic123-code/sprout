//! 找到用户装的本机 CLI（Claude Code、Codex），起它、读它、停它；两种共用这一份。只用它们公开的命令行；
//! 登录和凭据全归它们自己，这里不读、不传任何密钥。

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use windows_sys::Win32::System::{
    JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    },
    Threading::CREATE_NO_WINDOW,
};

/// 设置里写了路径就用它；没写就按 PATH 找 `names`，再看官方安装方式放的位置 `extra`（软件从开始菜单起时 PATH 不一定带上它们）。
pub fn find(configured: &str, names: &[&str], extra: &[PathBuf]) -> Option<PathBuf> {
    if !configured.is_empty() {
        return Some(PathBuf::from(configured)).filter(|p| p.is_file());
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).chain(extra.iter().cloned()).flat_map(|dir| names.iter().map(move |name| dir.join(name))).find(|p| p.is_file())
}

/// 跑一个只报状态的子命令（"登录了吗"），`wait` 内说完且退出码为 0 就是"是"。超时也算"否"，进程树照样收掉。
pub fn ok(mut command: Command, wait: Duration) -> bool {
    let Ok(job) = job() else { return false };
    let Ok(mut child) = command.creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
    // SAFETY：两个句柄都有效。
    unsafe { AssignProcessToJobObject(job.as_raw_handle() as _, child.as_raw_handle() as _) };
    let end = Instant::now() + wait;
    while Instant::now() < end {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    // SAFETY：job 是自己建的有效句柄；丢掉 job 时 KILL_ON_JOB_CLOSE 也会收，这里先收干净再等。
    unsafe { TerminateJobObject(job.as_raw_handle() as _, 1) };
    let _ = child.wait();
    false
}

/// 跑着的 CLI。丢掉它 = 连它起的子进程（kb-mcp；Codex 从 npm 装时还有 cmd、node 两层）一起结束：都装在一个 Job 里，软件崩了系统也会照样收掉。
pub(crate) struct Running {
    child: Child,
    job: OwnedHandle,
    /// 标准输出的行；进程那头关掉就断开。
    pub lines: Receiver<String>,
    errors: Option<JoinHandle<String>>,
}

pub(crate) fn spawn(mut command: Command, input: String) -> io::Result<Running> {
    let job = job()?;
    // 不弹黑窗口。kb-mcp 继承这个看不见的控制台。
    let mut child = command.creation_flags(CREATE_NO_WINDOW).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    // SAFETY：两个句柄都有效。CLI 要几百毫秒后才起 kb-mcp，进 Job 一定在它之前（子进程默认跟进同一个 Job）。
    if unsafe { AssignProcessToJobObject(job.as_raw_handle() as _, child.as_raw_handle() as _) } == 0 {
        let e = io::Error::last_os_error();
        let _ = child.kill();
        return Err(e);
    }
    let (mut stdin, stdout, mut stderr) = (child.stdin.take().expect("接了管道"), child.stdout.take().expect("接了管道"), child.stderr.take().expect("接了管道"));
    // 写、读各开一条线程：对方不收或不说话时，会话线程照样能看取消。写完丢掉 stdin，对方就知道话说完了。
    thread::spawn(move || stdin.write_all(input.as_bytes()));
    let (tx, lines) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let errors = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        String::from_utf8_lossy(&bytes).into_owned()
    });
    Ok(Running { child, job, lines, errors: Some(errors) })
}

impl Running {
    /// 结束整棵进程树，返回它在标准错误里说的话。
    pub fn stop(mut self) -> String {
        self.kill();
        self.errors.take().and_then(|t| t.join().ok()).unwrap_or_default()
    }

    fn kill(&mut self) {
        // SAFETY：job 是自己建的有效句柄。
        unsafe { TerminateJobObject(self.job.as_raw_handle() as _, 1) };
        let _ = self.child.wait();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.kill();
    }
}

/// 一个"关掉句柄就杀光里面进程"的 Job。
fn job() -> io::Result<OwnedHandle> {
    // SAFETY：不给安全属性和名字；建失败返回空。
    let h = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if h.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY：刚建成的句柄归这个 OwnedHandle。
    let owned = unsafe { OwnedHandle::from_raw_handle(h as _) };
    // SAFETY：全零是这个结构的合法值。
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY：指针和长度对应同一个结构。
    let ok = unsafe { SetInformationJobObject(h, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(owned)
}
