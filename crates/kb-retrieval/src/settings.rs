//! 检索设置：默认值在 `assets/retrieval/defaults.toml`，知识库文件夹里的 `settings.toml` 的 `[retrieval]` 逐项覆盖。

use std::path::Path;

use serde::Deserialize;

const DEFAULTS: &str = include_str!("../../../assets/retrieval/defaults.toml");

#[derive(Clone, Debug, Deserialize)]
pub struct Settings {
    pub embedder: String,
    pub top_k: usize,
    pub rrf_k: f32,
    pub related: usize,
    pub suggested_min_confidence: f32,
    pub budget_tokens: usize,
    pub snippet_chars: usize,
    /// 附件文字一块最多多少字（模型一次只看 `bge.max_tokens` 个词，超出的会被悄悄截掉，所以长页要拆）。
    pub chunk_chars: usize,
    pub batch: usize,
    pub tokens: TokenSettings,
    pub bge: BgeSettings,
}

#[derive(Clone, Debug, Deserialize)]
pub struct TokenSettings {
    pub per_char: f32,
    pub per_word: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BgeSettings {
    pub model: String,
    pub base_url: String,
    pub files: Vec<String>,
    pub max_tokens: usize,
    pub query_prefix: String,
    pub download_timeout_secs: u64,
    /// 下载失败后每次重试前等多久（秒）；用完最后一项后一直用最后一项。
    pub retry_backoff_secs: Vec<u64>,
}

impl Settings {
    /// vault 为 None：只用默认值（测试，和没有知识库文件夹的场合）。
    pub fn load(vault: Option<&Path>) -> Result<Settings, String> {
        let mut all = kb_settings::load(DEFAULTS, vault)?;
        let r = all.remove("retrieval").ok_or("缺 [retrieval]")?;
        r.try_into().map_err(|e| format!("[retrieval] 设置不对：{e}"))
    }
}
