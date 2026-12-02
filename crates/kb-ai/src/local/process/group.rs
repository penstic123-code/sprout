//! 类 Unix（macOS）：CLI 单独放进一个新进程组，结束时对整组发 SIGKILL，连它起的 kb-mcp 一起收掉。
//! 和 Windows 的 Job 不同，软件自己崩了系统不会替我们收；kb-mcp 走标准输入输出，CLI 没了它读到 EOF 也会自己退出。

use std::{
    io,
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Child, Command},
};

/// 按 PATH 找之外，再看官方安装方式和 Homebrew 放的位置（从 Finder 打开的软件 PATH 很短，不会含这些）。
pub(super) fn cli_candidates(cli: &str) -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let under = |sub: &[&str]| home.iter().map(|h| sub.iter().fold(h.clone(), |p, s| p.join(s))).collect::<Vec<_>>();
    let mut extra = under(&[".local", "bin"]);
    extra.extend(under(&[".claude", "local"]));
    extra.extend(under(&[".npm-global", "bin"]));
    extra.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    std::env::split_paths(&path).chain(extra).map(|dir| dir.join(cli)).collect()
}

pub(super) struct Tree;

impl Tree {
    pub fn new() -> io::Result<Tree> {
        Ok(Tree)
    }

    /// 起进程之前：自成一个进程组（组号 = 它自己的进程号）。
    pub fn prepare(&self, command: &mut Command) {
        command.process_group(0);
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
