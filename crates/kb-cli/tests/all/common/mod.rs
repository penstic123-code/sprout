//! 测试共用：每个测试一个临时知识库文件夹，用完必须删掉。

use std::{fs, path::PathBuf};

/// 系统临时目录下的 `kb-cli-test-<名>-<进程号>`。进程号会被重用：上次留下的同名文件夹必须真的删掉，
/// 否则测试是在旧库上跑的。
pub fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kb-cli-test-{name}-{}", std::process::id()));
    if d.exists() {
        fs::remove_dir_all(&d).unwrap();
    }
    d
}

/// 测试结尾：先放掉存储（Vault 的 drop 停监听、等写入线程），再删文件夹；删不掉就让测试失败，不静默留下。
pub fn remove(dir: PathBuf) {
    fs::remove_dir_all(&dir).unwrap();
}
