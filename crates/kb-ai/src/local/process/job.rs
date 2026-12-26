//! Windows：把 CLI 和它起的 kb-mcp 装进一个 Job，丢掉 Job 句柄系统就杀光里面的进程（软件崩了也一样）；不弹黑窗口。

use std::{
    io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::PathBuf,
    process::{Child, Command},
};

use windows_sys::Win32::System::{
    JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    },
    Threading::CREATE_NO_WINDOW,
};

/// 按 PATH 找之外，再看官方安装方式放的位置：Claude Code 的安装脚本、npm 全局目录（Codex）。
pub(super) fn cli_candidates(cli: &str) -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let under = |k: &str, sub: &[&str]| std::env::var_os(k).map(|h| sub.iter().fold(PathBuf::from(h), |p, s| p.join(s)));
    let extra = [
        under("USERPROFILE", &[".local", "bin"]),
        under("APPDATA", &["npm"]),
        under("LOCALAPPDATA", &["agy", "bin"]),
    ]
    .into_iter()
    .flatten();
    std::env::split_paths(&path).chain(extra).flat_map(|dir| [format!("{cli}.exe"), format!("{cli}.cmd")].map(|name| dir.join(name))).collect()
}

pub(super) struct Tree(OwnedHandle);

impl Tree {
    pub fn new() -> io::Result<Tree> {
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
        Ok(Tree(owned))
    }

    /// 起进程之前：不弹黑窗口。kb-mcp 继承这个看不见的控制台。
    pub fn prepare(&self, command: &mut Command) {
        command.creation_flags(CREATE_NO_WINDOW);
    }

    /// 起进程之后：装进 Job。CLI 要几百毫秒后才起 kb-mcp，进 Job 一定在它之前。
    pub fn adopt(&self, child: &Child) -> io::Result<()> {
        // SAFETY：两个句柄都有效。
        if unsafe { AssignProcessToJobObject(self.0.as_raw_handle() as _, child.as_raw_handle() as _) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// 结束整棵进程树。
    pub fn kill(&self, _child: &Child) {
        // SAFETY：句柄是自己建的有效句柄。
        unsafe { TerminateJobObject(self.0.as_raw_handle() as _, 1) };
    }
}
