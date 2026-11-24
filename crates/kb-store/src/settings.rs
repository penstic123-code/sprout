//! 存储层设置：默认值在 `assets/store/defaults.toml`，知识库文件夹里的 `settings.toml` 的 `[store]` 逐项覆盖（kb-settings）。

use std::path::Path;

use serde::Deserialize;

use crate::err::{fail, Res};

const DEFAULTS: &str = include_str!("../../../assets/store/defaults.toml");

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    /// 操作日志保留的完整记录条数。
    pub keep_ops: u64,
    /// WAL 文件的字节数上限，超过就 checkpoint。
    pub wal_limit: u64,
    /// 关库前空闲页超过这个百分比才 VACUUM。
    pub vacuum_free_percent: u64,
}

impl Settings {
    pub fn load(vault: &Path) -> Res<Settings> {
        let mut all = kb_settings::load(DEFAULTS, Some(vault)).map_err(fail)?;
        match all.remove("store") {
            Some(t) => t.try_into().map_err(|e| fail(format!("存储设置不对：{e}"))),
            None => Err(fail("存储设置缺 [store]")),
        }
    }
}
