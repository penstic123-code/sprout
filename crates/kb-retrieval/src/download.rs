//! 把模型文件从官方地址下到本机：`%APPDATA%\knowledge-engine\models\<model>\`。已有的不再下。

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

pub fn models_dir(model: &str) -> Result<PathBuf, String> {
    let appdata = std::env::var_os("APPDATA").ok_or("没有 APPDATA 环境变量")?;
    Ok(Path::new(&appdata).join("knowledge-engine").join("models").join(model))
}

/// 先写成 `.part` 再改名，中途断了不会留下半个文件当成好的。
pub fn ensure(dir: &Path, base_url: &str, files: &[String], timeout: Duration) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let http = reqwest::blocking::Client::builder().timeout(timeout).build().map_err(|e| e.to_string())?;
    for name in files {
        let dest = dir.join(name);
        if dest.exists() {
            continue;
        }
        let mut resp = http.get(format!("{base_url}/{name}")).send().and_then(|r| r.error_for_status()).map_err(|e| format!("下载 {name} 失败：{e}"))?;
        let part = dir.join(format!("{name}.part"));
        let mut f = fs::File::create(&part).map_err(|e| e.to_string())?;
        io::copy(&mut resp, &mut f).map_err(|e| format!("下载 {name} 中断：{e}"))?;
        drop(f);
        fs::rename(&part, &dest).map_err(|e| e.to_string())?;
    }
    Ok(())
}
