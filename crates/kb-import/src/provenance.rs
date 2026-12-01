//! 这次导入的来源记录怎么填（design/inbox.md 5.3「记住来源」）。记录的样子和读法在 `kb_domain::origin`，这里只管填：
//! 一次导入一个批次（几个来源、几百批写入都算同一次）；每个来源记最外层名字和位置指纹，每个文件记里面的相对路径。

use std::{fs, path::Path, time::SystemTime};

use chrono::{DateTime, Local};
use kb_domain::origin::{From, Origin};

/// 一次导入。
#[derive(Clone)]
pub struct Batch {
    id: String,
    at: String,
}

impl Batch {
    pub fn now() -> Batch {
        Batch { id: ulid::Ulid::from_datetime(std::time::SystemTime::now()).to_string(), at: Local::now().format("%Y-%m-%dT%H:%M").to_string() }
    }
}

/// 一次导入里的一个来源。
pub struct Provenance {
    batch: Batch,
    from: From,
    root: String,
    place: String,
}

impl Provenance {
    /// 人挑的（拖进来、选来的）来源：文件夹或单个文件。
    pub fn picked(batch: &Batch, source: &Path) -> Provenance {
        let folder = source.is_dir();
        // 盘符根（`D:\`）没有文件名，就叫盘符。
        let root = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| source.to_string_lossy().trim_end_matches(['\\', '/']).to_string());
        let place = if folder { fingerprint(source) } else { String::new() };
        Provenance { batch: batch.clone(), from: if folder { From::Folder } else { From::File }, root, place }
    }

    /// 投递口收的一个文件。
    pub fn dropped(batch: &Batch, file: &Path) -> Provenance {
        Provenance { from: From::Drop, ..Provenance::picked(batch, file) }
    }

    /// 来源里相对路径是 `rel` 的那个文件成的卡。
    pub fn file(&self, rel: &str) -> Origin {
        Origin { batch: self.batch.id.clone(), at: self.batch.at.clone(), from: self.from, root: self.root.clone(), place: self.place.clone(), path: rel.to_string(), date: None }
    }

    /// 导出文件 `rel` 里的一段对话。
    pub fn chat(&self, rel: &str, started: Option<SystemTime>) -> Origin {
        let date = started.map(|t| DateTime::<Local>::from(t).format("%Y-%m-%d").to_string());
        Origin { from: From::Chat, date, ..self.file(rel) }
    }
}

/// 最外层文件夹在这台电脑上的位置 → 16 位指纹：同一个文件夹（盘符、大小写写法不同也算）每次一样。
fn fingerprint(folder: &Path) -> String {
    let full = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    format!("{:016x}", kb_domain::fnv64(&full.to_string_lossy().to_lowercase()))
}
