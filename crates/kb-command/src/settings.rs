//! 命令层设置：默认值在 `assets/commands/defaults.toml`，知识库文件夹里的 `settings.toml` 逐项覆盖（kb-settings）。

use std::path::Path;

use serde::Deserialize;

const DEFAULTS: &str = include_str!("../../../assets/commands/defaults.toml");

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    pub replay: ReplaySettings,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ReplaySettings {
    pub cache_size: usize,
}

impl Settings {
    /// vault 为 None：只用默认值（测试、没有知识库文件夹的场合）。
    pub fn load(vault: Option<&Path>) -> Result<Settings, String> {
        toml::Value::Table(kb_settings::load(DEFAULTS, vault)?).try_into().map_err(|e| format!("命令层设置不对：{e}"))
    }
}
