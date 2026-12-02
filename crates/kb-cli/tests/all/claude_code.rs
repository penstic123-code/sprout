//! 本机 Claude Code 那条路，用假 CLI（一个批处理或 sh 脚本：记下参数、吐出录好的流）走一遍：回答和工具调用按软件内 AI 同样的样子落库，
//! 下一句带 `--resume`；总时限一到连它起的子进程一起结束。要 kb-mcp 和 kb 放在一起（整个工作区编过就是）。

use std::{fs, path::Path, process::Command, time::Instant};

use crate::common;

use kb_domain::{Block, Role, Store};
use kb_store::Vault;

const SAMPLE: &str = include_str!("../../../kb-ai/src/claude_code/stream_sample.jsonl");

/// 假 CLI：Windows 上是批处理，类 Unix 上是 sh 脚本；两份脚本做同一件事。
#[cfg(windows)]
fn script(dir: &Path, windows: &str, _unix: &str) -> std::path::PathBuf {
    fs::write(dir.join("fake.cmd"), format!("@echo off\r\necho %* >> \"%~dp0args.txt\"\r\n{windows}\r\n")).unwrap();
    dir.join("fake.cmd")
}

#[cfg(unix)]
fn script(dir: &Path, _windows: &str, unix: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("fake.sh");
    fs::write(&path, format!("#!/bin/sh\nd=$(dirname \"$0\")\necho \"$*\" >> \"$d/args.txt\"\n{unix}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn fake(dir: &Path, windows: &str, unix: &str, timeout: u64) {
    fs::write(dir.join("sample.jsonl"), SAMPLE).unwrap();
    let command = script(dir, windows, unix).to_string_lossy().replace('\\', "/");
    // 要执行的程序是本机级设置（知识库里写了也不认），所以假 CLI 写进本机级设置文件，由 `chat` 交给子进程。
    fs::write(dir.join("machine.toml"), format!("[ai.claude_code]\ncommand = '{command}'\ntimeout_secs = {timeout}\n")).unwrap();
}

fn chat(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_kb")).env(kb_settings::MACHINE_ENV, dir.join("machine.toml")).arg(dir).args(["chat", "看看白板", "--model", "claude-code"]).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn fake_cli_turn_is_stored_and_resumed() {
    let dir = common::temp("claude-code");
    drop(Vault::open(&dir).unwrap());
    fake(&dir, "type \"%~dp0sample.jsonl\"", "cat \"$d/sample.jsonl\"", 60);
    let first = chat(&dir, &[]);
    assert!(first.contains("[状态] 完成"), "{first}");
    let session = first.lines().find_map(|l| l.strip_prefix("[会话] ")).unwrap().to_string();
    chat(&dir, &["--session", &session]);

    let args = fs::read_to_string(dir.join("args.txt")).unwrap();
    let lines: Vec<&str> = args.lines().collect();
    assert!(!lines[0].contains("--resume") && lines[1].contains("--resume 9ef7dd06"), "{args}");
    assert!(lines.iter().all(|l| l.contains("--strict-mcp-config") && !l.contains("--bare") && !l.contains("dangerously")), "{args}");

    let vault = Vault::open(&dir).unwrap();
    let msgs = vault.messages(session.parse().unwrap()).unwrap();
    let shape: Vec<(Role, usize)> = msgs.iter().take(4).map(|m| (m.role, m.blocks.len())).collect();
    // 用户的话（概要、话、选中）→ 工具调用 → 结果 → 回答加会话记号。
    assert_eq!(shape, [(Role::User, 3), (Role::Assistant, 1), (Role::User, 1), (Role::Assistant, 2)]);
    assert!(matches!(&msgs[3].blocks[1], Block::CliSession { since: 0, .. }));
    // 续聊的第二句：概要没变就不再附。
    assert!(!msgs[4].blocks.iter().any(|b| matches!(b, Block::Context { .. })));
}

#[test]
fn timeout_kills_the_whole_tree() {
    let dir = common::temp("claude-code-hang");
    drop(Vault::open(&dir).unwrap());
    // ping 是批处理的子进程，也拿着标准输出和标准错误：整棵树没杀掉的话，这一轮要等它自己跑完。
    fake(&dir, "ping -n 60 127.0.0.1 > nul", "sleep 60 > /dev/null", 2);
    let began = Instant::now();
    let out = chat(&dir, &[]);
    assert!(out.contains("[状态] 超时"), "{out}");
    assert!(began.elapsed().as_secs() < 30);
}
