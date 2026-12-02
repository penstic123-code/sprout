//! 类 Unix（macOS）：CLI 单独放进一个新进程组，结束时对整组发 SIGKILL，连它起的 kb-mcp 一起收掉。
//! 和 Windows 的 Job 不同，软件自己崩了系统不会替我们收；kb-mcp 走标准输入输出，CLI 没了它读到 EOF 也会自己退出。

use std::{
    ffi::OsString,
    io::{self, Read},
    os::unix::{ffi::OsStringExt, process::CommandExt},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{mpsc, OnceLock},
    thread,
    time::Duration,
};

/// 登录 shell 的 PATH，只问一次：从 Finder 打开的软件 PATH 只有 /usr/bin:/bin:/usr/sbin:/sbin，用户装的 CLI
/// （npm 全局、nvm、Homebrew）不在里面，它们的脚本头 `#!/usr/bin/env node` 也找不到 node（退出码 127）。
/// 问 `$SHELL -lc 'printf %s "$PATH"'`，最多等 3 秒（shell 配置卡住就放弃，用当前 PATH）。
fn login_path() -> &'static OsString {
    static PATH: OnceLock<OsString> = OnceLock::new();
    PATH.get_or_init(|| {
        let current = std::env::var_os("PATH").unwrap_or_default();
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/zsh".into());
        // 自成进程组：超时要连 shell 起的子进程（rc 文件里的东西）一起杀，否则它们握着管道，读线程永远等不到 EOF。
        let spawned = Command::new(shell).args(["-lc", "printf %s \"$PATH\""]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).process_group(0).spawn();
        let Ok(mut child) = spawned else { return current };
        let mut out = child.stdout.take().expect("接了管道");
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = out.read_to_end(&mut bytes);
            let _ = tx.send(bytes);
        });
        let got = rx.recv_timeout(Duration::from_secs(3));
        Tree.kill(&child);
        let _ = child.wait();
        let login = got.map(OsString::from_vec).unwrap_or_default();
        // 登录 shell 的在前，当前的补在后面（去重不必要：重复项无害）。
        std::env::join_paths(std::env::split_paths(&login).chain(std::env::split_paths(&current))).unwrap_or(current)
    })
}

/// 按（登录 shell 的）PATH 找之外，再看官方安装方式、nvm 各版本和 Homebrew 放的位置。
pub(super) fn cli_candidates(cli: &str) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let under = |sub: &[&str]| home.iter().map(|h| sub.iter().fold(h.clone(), |p, s| p.join(s))).collect::<Vec<_>>();
    let mut extra = under(&[".local", "bin"]);
    extra.extend(under(&[".claude", "local"]));
    extra.extend(under(&[".npm-global", "bin"]));
    extra.extend(under(&[".nvm", "versions", "node"]).iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().map(|v| v.path().join("bin")));
    extra.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    std::env::split_paths(login_path()).chain(extra).map(|dir| dir.join(cli)).collect()
}

pub(super) struct Tree;

impl Tree {
    pub fn new() -> io::Result<Tree> {
        Ok(Tree)
    }

    /// 起进程之前：自成一个进程组（组号 = 它自己的进程号）；PATH 换成登录 shell 的，CLI 脚本里的 node 才找得到。
    pub fn prepare(&self, command: &mut Command) {
        command.process_group(0).env("PATH", login_path());
    }

    /// 起进程之后：进程组在起的时候已经定了，没有事要做。
    pub fn adopt(&self, _child: &Child) -> io::Result<()> {
        Ok(())
    }

    /// 结束整组进程。
    pub fn kill(&self, child: &Child) {
        // SAFETY：负的进程号 = 整个进程组；kill 对不存在的组只返回错误。
        unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
    }
}
