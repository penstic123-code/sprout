//! 往 `files/` 放文件（`Store::import_file` 的实现，design/canvas-objects.md「数据」、inbox.md 5.2）：
//! 一律复制，保留原名；同名同内容复用那份，同名不同内容加后缀（`名 2.png`，同笔记文件名的规则）。
//! 不经写入线程、不碰 SQLite：只是放一个文件，调用方（命令线程）随后才提交引用它的改动。

use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

use kb_domain::Import;

use kb_domain::note::file_stem;

/// 同一进程里临时文件不重名。
static SEQ: AtomicU64 = AtomicU64::new(0);

/// 把文件放进 dir（files/），返回它在里面的名字。
pub fn import(dir: &Path, file: Import) -> io::Result<String> {
    let (name, owned);
    let data: &[u8] = match file {
        Import::Path(p) => {
            owned = fs::read(p)?;
            name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            &owned
        }
        Import::Bytes { name: n, data } => {
            name = n.to_string();
            data
        }
    };
    fs::create_dir_all(dir)?;
    // 先整份写进临时文件，再用硬链接占名字：硬链接在名字已存在时失败（同 create_new），
    // 两处同时放同名文件也不会互相覆盖；写到一半失败或崩溃，正式名字下永远没有半截文件。
    let tmp = dir.join(format!(".import-{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let written = fs::File::create_new(&tmp).and_then(|mut f| f.write_all(data).and_then(|_| f.sync_all()));
    let out = written.and_then(|_| claim(dir, &tmp, &file_stem(&name), data));
    let _ = fs::remove_file(&tmp);
    out
}

/// 从 `名.扩展名` 起一个个试：空着就占下，已有同样内容就复用，否则下一个后缀。
fn claim(dir: &Path, tmp: &Path, name: &str, data: &[u8]) -> io::Result<String> {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    for n in 1.. {
        let cand = if n == 1 { name.to_string() } else { format!("{stem} {n}{ext}") };
        let path = dir.join(&cand);
        match fs::hard_link(tmp, &path) {
            Ok(()) => return Ok(cand),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if fs::metadata(&path)?.len() == data.len() as u64 && fs::read(&path)? == data {
                    return Ok(cand);
                }
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!("无限序列")
}
