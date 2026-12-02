//! 手动备份和从备份恢复（docs/design/data.md「备份和恢复」）。一个 zip 装下恢复整个库要的一切：
//! 库文件夹里除了锁、日志、缓存之外的全部文件（notes/、files/、inbox/、settings.toml、.kb/ 下的小文件），
//! 加一份一致的 SQLite 副本（`Store::backup_db`，写入线程上 `VACUUM INTO`；活着的 WAL 库不能直接复制文件）。
//! SQLite 里只有这里才有的东西（闪卡复习记忆、阅读位置、操作日志、白板位置……）因此都跟着走。
//! 恢复永远写进一个新文件夹（先写在 `<目录>.partial`，通了再改名），不碰当前库。命令行和界面共用这两个函数。

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

use kb_domain::Store;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

/// 压缩包里放 SQLite 副本的位置（同它在库里的位置）。
const DB: &str = ".kb/kb.sqlite";
/// 压缩包里的标记：认得出"这是本程序的备份"，将来改格式时按它分流。
const MARK: &str = "kb-backup.txt";
const FORMAT: &str = "knowledge-engine backup 1";

/// 不进备份的路径（相对库根，用 `/`）：数据库本体和它的 WAL（换成副本）、主人锁、日志、可重算的缓存、损坏时挪走的旧库、备份自己的半成品。
fn skipped(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    rel.starts_with(".kb/kb.sqlite")
        || rel == ".kb/owner.lock"
        || rel.starts_with(".kb/logs/")
        || rel.starts_with(".kb/cache/")
        || name.contains(".broken-")
        || name.ends_with(".zip.partial")
        || name.ends_with(".db.tmp")
}

/// 默认文件名：`<产品名> 备份 2026-12-02 0830.zip`（本机时间）。产品名由 kb-app 传来（brand.rs 是唯一的家）。
pub fn backup_name(product: &str) -> String {
    chrono::Local::now().format(&format!("{product} 备份 %Y-%m-%d %H%M.zip")).to_string()
}

/// 目标必须在库外：打包会走遍库文件夹，目标在里面就把自己的半成品和旧备份也装进去，越备越大。
/// 目标文件还不存在，所以比它的上级（规范路径，同 kb-import `export` 的做法）。
fn outside(vault: &Path, out: &Path) -> Result<(), String> {
    let vault = fs::canonicalize(vault).map_err(|e| format!("找不到知识库 {}：{e}", vault.display()))?;
    let abs = std::path::absolute(out).map_err(|e| format!("备份位置不对：{e}"))?;
    let dir = abs.parent().ok_or("备份位置不对")?;
    let dir = fs::canonicalize(dir).map_err(|e| format!("备份位置不对：{e}"))?;
    if dir.starts_with(&vault) {
        return Err("不能备份到知识库里面，请换一个文件夹".into());
    }
    Ok(())
}

/// 把 `vault` 备份成 `out`（一个 .zip，已存在就报错，不覆盖；不能在库里面）。`store` 是这个库正开着的存储。
/// 数据库副本和文件打包都在写入线程上连着做（`Store::backup_db` 的 `then`），所以整个包是同一个时间点。
pub fn backup(store: &dyn Store, vault: &Path, out: &Path) -> Result<PathBuf, String> {
    outside(vault, out)?;
    if out.exists() {
        return Err(format!("{} 已经有了", out.display()));
    }
    // 副本放在备份文件旁边（同一个盘，不占系统临时目录），打完包就删。
    let db = out.with_extension("db.tmp");
    let part = out.with_extension("zip.partial");
    // 先独占 .partial：同名的另一次备份还在做时这里直接失败，不踩它的临时文件（不失败的那次才有权删这两个临时文件）。
    fs::OpenOptions::new().write(true).create_new(true).open(&part).map_err(|e| if e.kind() == io::ErrorKind::AlreadyExists { "正在备份".to_string() } else { format!("备份失败：{e}") })?;
    let _ = fs::remove_file(&db);
    let (v, d, p) = (vault.to_path_buf(), db.clone(), part.clone());
    let made = store.backup_db(&db, Box::new(move || pack(&v, &d, &p))).map_err(|e| format!("备份失败：{e}"));
    let _ = fs::remove_file(&db);
    made.and_then(|()| fs::rename(&part, out).map_err(|e| e.to_string())).inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })?;
    Ok(out.to_path_buf())
}

fn pack(vault: &Path, db: &Path, out: &Path) -> Result<(), String> {
    let fail = |e: &dyn std::fmt::Display| format!("写备份失败：{e}");
    let mut zip = ZipWriter::new(File::create(out).map_err(|e| fail(&e))?);
    let plain = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file(MARK, plain).map_err(|e| fail(&e))?;
    zip.write_all(FORMAT.as_bytes()).map_err(|e| fail(&e))?;
    let mut add = |name: &str, path: &Path| -> Result<(), String> {
        let len = fs::metadata(path).map_err(|e| format!("读 {} 失败：{e}", path.display()))?.len();
        zip.start_file(name, plain.large_file(len > u32::MAX as u64)).map_err(|e| fail(&e))?;
        io::copy(&mut File::open(path).map_err(|e| format!("读 {} 失败：{e}", path.display()))?, &mut zip).map_err(|e| fail(&e))?;
        Ok(())
    };
    add(DB, db)?;
    let mut stack = vec![(vault.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        for e in fs::read_dir(&dir).map_err(|e| format!("读 {} 失败：{e}", dir.display()))? {
            let e = e.map_err(|e| e.to_string())?;
            let name = format!("{rel}{}", e.file_name().to_string_lossy());
            if skipped(&name) {
                continue;
            }
            if e.file_type().map_err(|e| e.to_string())?.is_dir() {
                stack.push((e.path(), format!("{name}/")));
            } else {
                add(&name, &e.path())?;
            }
        }
    }
    zip.finish().map_err(|e| fail(&e))?;
    Ok(())
}

/// 把备份 `zip` 恢复成新文件夹 `dest`（必须还不存在）。数据库做一遍 `quick_check`，坏的备份当场报错，不留半成品。
pub fn restore(zip: &Path, dest: &Path) -> Result<PathBuf, String> {
    if dest.exists() {
        return Err(format!("{} 已经有了", dest.display()));
    }
    let part = PathBuf::from(format!("{}.partial", dest.display()));
    let _ = fs::remove_dir_all(&part);
    unpack(zip, &part).and_then(|()| fs::rename(&part, dest).map_err(|e| e.to_string())).inspect_err(|_| {
        let _ = fs::remove_dir_all(&part);
    })?;
    Ok(dest.to_path_buf())
}

fn unpack(zip: &Path, dir: &Path) -> Result<(), String> {
    let mut a = ZipArchive::new(File::open(zip).map_err(|e| format!("打不开备份：{e}"))?).map_err(|e| format!("不是备份文件：{e}"))?;
    let mark = a.by_name(MARK).map_err(|_| "不是备份文件".to_string())?;
    let text = io::read_to_string(mark).map_err(|e| e.to_string())?;
    if text != FORMAT {
        return Err("备份来自不认识的版本".into());
    }
    for i in 0..a.len() {
        let mut f = a.by_index(i).map_err(|e| e.to_string())?;
        // 只认库内的相对路径：带 .. 或绝对路径的条目不写（防止恶意压缩包写到库外）。
        let rel = f.enclosed_name().filter(|p| p.components().all(|c| matches!(c, Component::Normal(_)))).ok_or_else(|| "备份里有不合规的路径".to_string())?;
        if f.is_dir() || rel == Path::new(MARK) {
            continue;
        }
        let to = dir.join(rel);
        fs::create_dir_all(to.parent().unwrap_or(dir)).map_err(|e| e.to_string())?;
        io::copy(&mut f, &mut File::create(&to).map_err(|e| e.to_string())?).map_err(|e| format!("写 {} 失败：{e}", to.display()))?;
    }
    quick_check(&dir.join(DB)).map_err(|e| format!("备份里{e}"))?;
    Ok(())
}

/// 数据库文件过一遍 `quick_check`（只读打开）：打不开、不是 ok 各回一句原因。恢复和移动库共用这一份。
pub fn quick_check(db: &Path) -> Result<(), String> {
    let c = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| "没有数据库".to_string())?;
    let ok: String = c.query_row("PRAGMA quick_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if ok == "ok" { Ok(()) } else { Err("数据库是坏的".into()) }
}

/// 备份旁边第一个没被占的恢复文件夹名：`Sprout 备份 2026-12-02 0830 恢复`、`… 恢复 2`……
pub fn restore_dir_for(zip: &Path) -> PathBuf {
    let stem = zip.file_stem().map_or_else(|| "备份".into(), |s| s.to_string_lossy().into_owned());
    let base = zip.parent().unwrap_or(Path::new(".")).to_path_buf();
    (1..)
        .map(|n| base.join(if n == 1 { format!("{stem} 恢复") } else { format!("{stem} 恢复 {n}") }))
        .find(|p| !p.exists())
        .expect("总有一个没被占的名字")
}
