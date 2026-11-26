//! 导入的设置：默认值在 `assets/import/defaults.toml` 的 `[import]`（和取文字、read 同一张表），知识库 `settings.toml` 逐项覆盖（kb-settings）。

use std::path::{Path, PathBuf};

use serde::Deserialize;

const DEFAULTS: &str = include_str!("../../../assets/import/defaults.toml");

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    /// 每批几张卡（一批一个 batch、一次写入）。
    pub chunk: usize,
    /// `inbox/` 之外的投递口；相对路径按知识库文件夹算。
    pub drop_dirs: Vec<PathBuf>,
}

impl Settings {
    pub fn load(vault: Option<&Path>) -> Result<Settings, String> {
        let mut all = kb_settings::load(DEFAULTS, vault)?;
        match all.remove("import") {
            Some(t) => t.try_into().map_err(|e| format!("导入设置不对：{e}")),
            None => Err("导入设置缺 [import]".into()),
        }
    }
}
