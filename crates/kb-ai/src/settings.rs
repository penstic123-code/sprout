//! AI 设置：默认值在 `assets/prompts/ai-defaults.toml`，知识库文件夹里的 `settings.toml` 逐项覆盖。
//! 模型名、接口地址、每轮最大输出都在这里，代码里不写死（extending.md）。

use std::{fs, path::Path};

use serde::Deserialize;

const DEFAULTS: &str = include_str!("../../../assets/prompts/ai-defaults.toml");

#[derive(Clone, Debug, Deserialize)]
pub struct AiSettings {
    pub provider: String,
    pub max_tool_calls: usize,
    pub history_messages: usize,
    pub summary_max_items: usize,
    pub tools_exclude: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ClaudeSettings {
    pub model: String,
    /// 设置面板里可选的模型。
    pub choices: Vec<String>,
    pub base_url: String,
    pub api_version: String,
    pub max_output_tokens: u32,
    pub timeout_secs: u64,
    pub effort: String,
    pub fallbacks: bool,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub ai: AiSettings,
    pub claude: ClaudeSettings,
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

impl Settings {
    /// 读知识库文件夹里的 `settings.toml`（没有就全用默认）。
    pub fn load(vault: &Path) -> Result<Settings, String> {
        let mut all: toml::Table = DEFAULTS.parse().map_err(|e| format!("默认设置坏了：{e}"))?;
        if let Ok(text) = fs::read_to_string(vault.join("settings.toml")) {
            merge(&mut all, text.parse().map_err(|e| format!("settings.toml 读不懂：{e}"))?);
        }
        #[derive(Deserialize)]
        struct Models {
            claude: ClaudeSettings,
        }
        #[derive(Deserialize)]
        struct File {
            ai: AiSettings,
            model: Models,
        }
        let f: File = toml::Value::Table(all).try_into().map_err(|e| format!("settings.toml 的 AI 设置不对：{e}"))?;
        Ok(Settings { ai: f.ai, claude: f.model.claude })
    }

    /// 把选中的 Claude 模型写进知识库的 `settings.toml`（只改 `[model.claude] model` 这一项，其余原样保留；注释会丢）。
    pub fn save_model(vault: &Path, model: &str) -> Result<(), String> {
        let path = vault.join("settings.toml");
        let mut all: toml::Table = match fs::read_to_string(&path) {
            Ok(text) => text.parse().map_err(|e| format!("settings.toml 读不懂：{e}"))?,
            Err(_) => toml::Table::new(),
        };
        let mut over = toml::Table::new();
        over.insert("model".into(), toml::Value::Table(toml::Table::from_iter([("claude".to_string(), toml::Value::Table(toml::Table::from_iter([("model".to_string(), toml::Value::String(model.into()))])))])));
        merge(&mut all, over);
        fs::write(&path, toml::to_string(&all).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
}
