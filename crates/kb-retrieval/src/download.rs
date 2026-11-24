//! 把模型文件从官方地址下到本机：`%APPDATA%\knowledge-engine\models\<model>\`。已有的不再下。

use reqwest::StatusCode;
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

pub fn models_dir(model: &str) -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA").ok_or("没有 APPDATA 环境变量")?;
    Ok(Path::new(&appdata).join("knowledge-engine").join("models").join(model))
}

/// 先写成 `.part` 再改名：中途断了，半个文件留在 `.part` 里，不会被当成好的；下次从断点接着下（Range）。
/// 服务器不认 Range（回 200 整个文件）就从头写；`.part` 比实际文件还长（416）说明它坏了，删掉，下次重下。
pub fn ensure(dir: &Path, base_url: &str, files: &[String], timeout: Duration) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let http = reqwest::blocking::Client::builder().timeout(timeout).build().map_err(|e| e.to_string())?;
    for name in files {
        let dest = dir.join(name);
        if dest.exists() {
            continue;
        }
        let part = dir.join(format!("{name}.part"));
        let have = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        let mut rq = http.get(format!("{base_url}/{name}"));
        if have > 0 {
            rq = rq.header("Range", format!("bytes={have}-"));
        }
        let resp = rq.send().map_err(|e| format!("下载 {name} 失败：{e}"))?;
        if resp.status() == StatusCode::RANGE_NOT_SATISFIABLE {
            let _ = fs::remove_file(&part);
            return Err(format!("下载 {name}：断点文件作废，已删，等下次重下"));
        }
        let mut resp = resp.error_for_status().map_err(|e| format!("下载 {name} 失败：{e}"))?;
        let resume = resp.status() == StatusCode::PARTIAL_CONTENT;
        let mut f = fs::OpenOptions::new().create(true).write(true).append(resume).truncate(!resume).open(&part).map_err(|e| e.to_string())?;
        io::copy(&mut resp, &mut f).map_err(|e| format!("下载 {name} 中断：{e}"))?;
        drop(f);
        fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    }
    Ok(())
}
