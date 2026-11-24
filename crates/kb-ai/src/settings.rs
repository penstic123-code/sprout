//! AI 设置：默认值在 `assets/prompts/ai-defaults.toml`，知识库文件夹里的 `settings.toml` 逐项覆盖。
//! 模型名、接口地址、每轮最大输出都在这里，代码里不写死（extending.md）。

use std::path::Path;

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

impl Settings {
    /// 读知识库文件夹里的 `settings.toml`（没有就全用默认；vault 为 None 只用默认）。
    pub fn load(vault: Option<&Path>) -> Result<Settings, String> {
        let all = kb_settings::load(DEFAULTS, vault)?;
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
        kb_settings::set(vault, &["model", "claude", "model"], toml::Value::String(model.into()))
    }
}
