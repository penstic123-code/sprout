//! 找到用户装的本机 CLI（Claude Code、Codex），起它、读它、停它；两种共用这一份。只用它们公开的命令行；
//! 登录和凭据全归它们自己，这里不读、不传任何密钥。

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, Sender},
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
    /// 往标准输入写的话。取走（`hang_up`）= 关上标准输入：一次性的进程靠它知道话说完了；常驻的一直开着，一轮写一行。
    input: Option<Sender<String>>,
}

pub(crate) fn spawn(mut command: Command) -> io::Result<Running> {
    let tree = Tree::new()?;
    tree.prepare(&mut command);
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Err(e) = tree.adopt(&child) {
        let _ = child.kill();
        return Err(e);
    }
    let (mut stdin, stdout, mut stderr) = (child.stdin.take().expect("接了管道"), child.stdout.take().expect("接了管道"), child.stderr.take().expect("接了管道"));
    // 写、读各开一条线程：对方不收或不说话时，会话线程照样能看取消。发话的一头丢掉，写线程收尾、丢掉 stdin。
    let (input, said) = mpsc::channel::<String>();
    thread::spawn(move || {
        for text in said {
            if stdin.write_all(text.as_bytes()).and_then(|()| stdin.flush()).is_err() {
                break;
            }
        }
    });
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
    Ok(Running { child: Some(child), tree, lines, errors: Some(errors), input: Some(input) })
}

impl Running {
    /// 往标准输入写一段话（写线程去写，这里不等）。
    pub fn say(&self, text: String) {
        if let Some(input) = &self.input {
            let _ = input.send(text);
        }
    }

    /// 进程还在不在（常驻的在两轮之间可能自己没了）。
    pub fn alive(&mut self) -> bool {
        self.child.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)))
    }

    /// 进程号（测试看它是不是真的收掉了）。
    #[cfg(test)]
    pub fn id(&self) -> u32 {
        self.child.as_ref().map_or(0, Child::id)
    }

    /// 关上标准输入（写完已经交出去的话之后）。
    pub fn hang_up(&mut self) {
        self.input = None;
    }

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
