//! 找到用户装的本机 CLI（Claude Code、Codex），起它、读它、停它；两种共用这一份。只用它们公开的命令行；
//! 登录和凭据全归它们自己，这里不读、不传任何密钥。

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

#[cfg(unix)]
#[path = "process/group.rs"]
mod tree;
#[cfg(windows)]
#[path = "process/job.rs"]
mod tree;

use tree::Tree;

/// 设置里写了路径就用它；没写就按 PATH 找 `cli`（"claude" / "codex"），再看各平台官方安装方式放的位置
/// （软件从开始菜单 / Finder 起时 PATH 不一定带上它们）。各平台的找法在 `tree` 里，和杀进程树放一起。
pub fn find(configured: &str, cli: &str) -> Option<PathBuf> {
    if !configured.is_empty() {
        return Some(PathBuf::from(configured)).filter(|p| p.is_file());
    }
    tree::cli_candidates(cli).into_iter().find(|p| p.is_file())
}

/// 和本程序放在一起的 kb-mcp（本机 CLI 的知识库工具）；Windows 带 .exe，macOS 不带。
pub fn mcp_beside(exe: &Path) -> PathBuf {
    exe.with_file_name(format!("kb-mcp{}", std::env::consts::EXE_SUFFIX))
}

/// 跑一个只报状态的子命令（"登录了吗"），`wait` 内说完且退出码为 0 就是"是"。超时也算"否"，进程树照样收掉。
pub fn ok(mut command: Command, wait: Duration) -> bool {
    let Ok(tree) = Tree::new() else { return false };
    tree.prepare(&mut command);
    let Ok(mut child) = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return false };
    let _ = tree.adopt(&child);
    let end = Instant::now() + wait;
    while Instant::now() < end {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    tree.kill(&child);
    let _ = child.wait();
    false
}

/// 跑着的 CLI。丢掉它 = 连它起的子进程（kb-mcp；Codex 从 npm 装时还有 cmd、node 两层）一起结束：Windows 装在一个 Job 里（软件崩了系统也会收），类 Unix 用进程组。
pub(crate) struct Running {
    /// 杀过、收过（wait）就取走：之后再杀会打到被系统复用的进程号上。
    child: Option<Child>,
    tree: Tree,
    /// 标准输出的行；进程那头关掉就断开。
    pub lines: Receiver<String>,
    errors: Option<JoinHandle<String>>,
}

pub(crate) fn spawn(mut command: Command, input: String) -> io::Result<Running> {
    let tree = Tree::new()?;
    tree.prepare(&mut command);
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Err(e) = tree.adopt(&child) {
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
    Ok(Running { child: Some(child), tree, lines, errors: Some(errors) })
}

impl Running {
    /// 结束整棵进程树，返回它在标准错误里说的话。
    pub fn stop(mut self) -> String {
        self.kill();
        self.errors.take().and_then(|t| t.join().ok()).unwrap_or_default()
    }

    /// 只杀一次：`stop` 杀完收掉之后，丢掉时（Drop）不再杀。
    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            self.tree.kill(&child);
            let _ = child.wait();
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.kill();
    }
}
