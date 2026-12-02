//! 本机 CLI 公共循环的测试：用一个只往标准错误说话就退出的小命令代替真 CLI（不碰任何登录）。

use std::{process::Command, sync::atomic::AtomicBool};

use super::*;

fn said(text: &str) -> Command {
    #[cfg(windows)]
    let mut c = Command::new("cmd");
    #[cfg(windows)]
    c.args(["/C", "echo", &format!("{text}>&2")]);
    #[cfg(unix)]
    let mut c = Command::new("sh");
    #[cfg(unix)]
    c.args(["-c", &format!("echo {text} >&2")]);
    c
}

/// 进程没说完最后一行就退出：聊天和不带工具的问答走同一个 `run`，都按它在标准错误里说的话归类（这里是登录失效），不是只截一段原文。
#[test]
fn silent_exit_is_classified_from_stderr() {
    let settings = Settings::load(None).unwrap();
    let cli = LocalCli::new(Local::ClaudeCode, &std::env::temp_dir(), &settings, Task::Chat, false).unwrap();
    let status = cli.run(said("authentication_error"), String::new(), &AtomicBool::new(false), |_| None);
    assert_eq!(status, Status::CliLogin(Local::ClaudeCode));
}
