//! 原子写文件：先写同目录的临时文件并落盘，再改名盖上去。读的人看到的要么是旧的、要么是新的；
//! 断电或被杀留下的是完整的旧文件，不会是写了一半的。全程序写"不能写坏的文件"都走这一个。
//! 放在这里是因为它是最底层、谁都能依赖的 crate（kb-settings 自己也要用）。

use std::{fs, io, io::Write, path::Path};

/// 临时文件名带进程号：界面和 kb-cli 同时写同一个文件也不会共用临时文件。
/// 同一进程里一个文件的写入本来就排在一条线程上（写入线程、命令线程），不会自己撞自己。
/// 后缀固定是 `.tmp`，被强杀后留下的残片由打开知识库时按这个后缀清掉。
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = path.with_file_name(format!("{name}.{}.tmp", std::process::id()));
    // sync_all 在改名之前：断电后不会留下改了名却没落盘的空文件。
    let out = fs::File::create(&tmp).and_then(|mut f| f.write_all(bytes).and_then(|()| f.sync_all())).and_then(|()| fs::rename(&tmp, path));
    if out.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    out
}
