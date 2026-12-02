//! Unix 域套接字（macOS 和别的类 Unix）：套接字文件放在当前用户自己的临时目录里（macOS 的 TMPDIR 是每用户一份），
//! 建好立刻改成只有本人能读写（0600）；不开网络端口。路径取知识库规范路径的 fnv64，同一个库同一个名字。
//! 别人先占了这个名字就建不成：文件在、而且有人接 = 被占；文件在、没人接 = 上次崩溃留下的，删了重建。

use std::{
    fs,
    io::{self},
    os::unix::{fs::PermissionsExt, net::{UnixListener, UnixStream}},
    path::{Path, PathBuf},
    thread,
};

use super::{read_frame, ReadWrite, CREATE_TRIES, READ_TIMEOUT, RETRY};

impl ReadWrite for UnixStream {
    fn read_frame_timed(&mut self) -> io::Result<serde_json::Value> {
        // 套接字自带读超时：超时读返回错误，和 Windows 那边取消读一样。
        self.set_read_timeout(Some(READ_TIMEOUT))?;
        read_frame(&*self)
    }
}

pub(super) fn name(vault: &Path) -> io::Result<String> {
    let full = fs::canonicalize(vault)?;
    // macOS 默认文件系统不分大小写，和 Windows 一样先转小写再取哈希。
    let file = format!("knowledge-engine-{:016x}.sock", kb_domain::fnv64(&full.to_string_lossy().to_lowercase()));
    Ok(user_temp_dir().join(file).to_string_lossy().into_owned())
}

/// 套接字所在的每用户目录。app 和 kb-mcp 必须算出同一个：macOS 用系统给的 `_CS_DARWIN_USER_TEMP_DIR`
/// （不看环境变量 TMPDIR，Finder 起的软件和被 MCP 客户端起的 kb-mcp 的环境不一样）；别的类 Unix 看 TMPDIR 再退回 /tmp。
fn user_temp_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        let mut buf = [0u8; 1024];
        // SAFETY：buf 长度如实传入；confstr 成功时写入以 NUL 结尾的路径并返回含 NUL 的长度。
        let n = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, buf.as_mut_ptr().cast(), buf.len()) };
        if n > 1 && n <= buf.len() {
            return PathBuf::from(String::from_utf8_lossy(&buf[..n - 1]).into_owned());
        }
    }
    std::env::temp_dir()
}

/// 没有套接字文件、或有文件但没人接（上次崩溃留下的），都当"没有服务端"。
pub(super) fn connect(name: &str) -> io::Result<Option<UnixStream>> {
    match UnixStream::connect(name) {
        Ok(s) => Ok(Some(s)),
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => Ok(None),
        Err(e) => Err(e),
    }
}

/// 服务端。丢掉它 = 关套接字并删文件。
pub(super) struct Server {
    listener: UnixListener,
    path: PathBuf,
}

impl Server {
    pub fn create(name: &str) -> io::Result<Server> {
        let mut tries = 1;
        loop {
            match UnixListener::bind(name) {
                Ok(listener) => {
                    fs::set_permissions(name, fs::Permissions::from_mode(0o600))?;
                    return Ok(Server { listener, path: name.into() });
                }
                Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
                    // 没人接的旧文件删掉再试；有人接就是上一个主人还没关完（或被冒名），稍等再试。
                    if connect(name)?.is_none() {
                        let _ = fs::remove_file(name);
                    }
                }
                Err(e) => return Err(e),
            }
            if tries >= CREATE_TRIES {
                return Err(io::Error::from(io::ErrorKind::AddrInUse));
            }
            tries += 1;
            thread::sleep(RETRY);
        }
    }

    /// 等一个客户端连上；连上就把这条连接交给 `serve`，`serve` 返回后断开。返回有没有客户端连上。
    pub fn accept(&self, serve: impl FnOnce(&mut dyn ReadWrite)) -> bool {
        match self.listener.accept() {
            Ok((mut conn, _)) => {
                serve(&mut conn);
                true
            }
            Err(_) => {
                thread::sleep(RETRY);
                false
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
