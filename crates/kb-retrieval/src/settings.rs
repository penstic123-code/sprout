//! 检索设置：默认值在 `assets/retrieval/defaults.toml`，知识库文件夹里的 `settings.toml` 的 `[retrieval]` 逐项覆盖。

use std::{fs, path::Path};

use serde::Deserialize;

const DEFAULTS: &str = include_str!("../../../assets/retrieval/defaults.toml");

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    pub embedder: String,
    pub top_k: usize,
    pub rrf_k: f32,
    pub related: usize,
    pub budget_tokens: usize,
    pub snippet_chars: usize,
    pub batch: usize,
    pub bge: BgeSettings,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BgeSettings {
    pub model: String,
    pub base_url: String,
    pub files: Vec<String>,
    pub max_tokens: usize,
    pub query_prefix: String,
    pub download_timeout_secs: u64,
}

/// 把 `over` 逐项并进 `base`：表递归合并，其余整项替换。
fn merge(base: &mut toml::Table, over: toml::Table) {
    for (k, v) in over {
        match (base.get_mut(&k), v) {
            (Some(toml::Value::Table(b)), toml::Value::Table(o)) => merge(b, o),
            (_, v) => {
                base.insert(k, v);
            }
        }
    }
}

fn defaults() -> toml::Table {
    DEFAULTS.parse().expect("检索默认设置能解析")
}

impl Settings {
    pub fn load(vault: &Path) -> Result<Settings, String> {
        let mut all = defaults();
        if let Ok(text) = fs::read_to_string(vault.join("settings.toml")) {
            merge(&mut all, text.parse().map_err(|e| format!("settings.toml 读不懂：{e}"))?);
        }
        let r = all.remove("retrieval").ok_or("缺 [retrieval]")?;
        r.try_into().map_err(|e| format!("[retrieval] 设置不对：{e}"))
    }

    /// 只用默认值（测试，和没有知识库文件夹的场合）。
    pub fn defaults() -> Settings {
        defaults().remove("retrieval").expect("默认设置有 retrieval 表").try_into().expect("默认设置字段齐全")
    }
}
