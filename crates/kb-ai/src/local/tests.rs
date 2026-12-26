//! 本机 CLI 公共循环的测试：用几个系统自带的小命令代替真 CLI（不碰任何登录、不发任何提问）。

use std::{process::Command, sync::atomic::AtomicBool, thread, time::Duration};

use super::{resident::{Proc, Slot}, *};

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

/// 一直不退的进程（当作两轮之间闲着的常驻 CLI）。
fn idle() -> Command {
    #[cfg(windows)]
    let mut c = Command::new("ping");
    #[cfg(windows)]
    c.args(["-n", "60", "127.0.0.1"]);
    #[cfg(unix)]
    let mut c = Command::new("sleep");
    #[cfg(unix)]
    c.arg("60");
    c
}

fn proc(c: Command, conversation: Option<&str>) -> Proc {
    Proc { running: process::spawn(c).unwrap(), key: String::new(), conversation: conversation.map(String::from), _files: Files::default() }
}

/// 系统里还有没有这个进程。
fn exists(pid: u32) -> bool {
    #[cfg(windows)]
    let out = Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().unwrap();
    #[cfg(unix)]
    let out = Command::new("ps").args(["-p", &pid.to_string(), "-o", "pid="]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).split_whitespace().any(|w| w == pid.to_string())
}

/// 进程没说完最后一行就退出：聊天和不带工具的问答走同一个 `talk`，都按它在标准错误里说的话归类（这里是登录失效），不是只截一段原文。
#[test]
fn silent_exit_is_classified_from_stderr() {
    let settings = Settings::load(None).unwrap();
    let cli = LocalCli::new(Local::ClaudeCode, &std::env::temp_dir(), &settings, Task::Chat, false).unwrap();
    let (status, kept) = cli.talk(proc(said("authentication_error"), None), "", &AtomicBool::new(false), |_| None);
    assert_eq!(status, Status::CliLogin(Local::ClaudeCode));
    assert!(kept.is_none());
}

/// 崩溃恢复：常驻进程在两轮之间自己没了，下一轮不拿它（拿了只会白白失败一轮），而是现起一个；别的对话的也不拿。
#[test]
fn dead_or_other_resident_is_not_reused() {
    let slot = Slot::default();
    let mut crashed = proc(said("bye"), Some("a"));
    while crashed.running.alive() {
        thread::sleep(Duration::from_millis(20));
    }
    slot.put(crashed);
    assert!(slot.take(Some("a")).is_none());
    slot.put(proc(idle(), Some("a")));
    assert!(slot.take(Some("b")).is_none());
    slot.put(proc(idle(), Some("a")));
    assert!(slot.take(Some("a")).is_some());
}

/// 回收：顶掉的、连同格子一起丢掉的常驻进程当场结束（退出应用、换连接 / 模型重建聊天都走这里），不留孤儿。
#[test]
fn replaced_or_dropped_resident_is_ended() {
    let (first, second) = (proc(idle(), None), proc(idle(), None));
    let (a, b) = (first.running.id(), second.running.id());
    let slot = Slot::default();
    slot.put(first);
    slot.put(second);
    assert!(!exists(a));
    assert!(exists(b));
    drop(slot);
    assert!(!exists(b));
}
