//! 找到用户装的 Claude Code，起它、读它、停它。只用它公开的命令行；登录和凭据全归它自己，这里不读、不传任何密钥。
//! 把 CLI 和它起的子进程当一棵树管：Windows 用 Job（`job.rs`），类 Unix 用进程组（`group.rs`）。

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
};

#[cfg(unix)]
#[path = "process/group.rs"]
mod tree;
#[cfg(windows)]
#[path = "process/job.rs"]
mod tree;

use tree::Tree;

/// 设置里写了路径就用它；没写就按 PATH 找，再看各平台官方安装脚本放的位置。
pub fn find(configured: &str) -> Option<PathBuf> {
    if !configured.is_empty() {
        return Some(PathBuf::from(configured)).filter(|p| p.is_file());
    }
    tree::cli_candidates().into_iter().find(|p| p.is_file())
}

/// 跑着的 CLI。丢掉它 = 连它起的子进程（kb-mcp）一起结束：都装在一个 Job 里，软件崩了系统也会照样收掉。
pub(crate) struct Running {
    child: Child,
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
    Ok(Running { child, tree, lines, errors: Some(errors) })
}

impl Running {
    /// 结束整棵进程树，返回它在标准错误里说的话。
    pub fn stop(mut self) -> String {
        self.kill();
        self.errors.take().and_then(|t| t.join().ok()).unwrap_or_default()
    }

    fn kill(&mut self) {
        self.tree.kill(&self.child);
        let _ = self.child.wait();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.kill();
    }
}
