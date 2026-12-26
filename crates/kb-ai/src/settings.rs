//! AI 设置：默认值在 `assets/prompts/ai-defaults.toml`，知识库文件夹里的 `settings.toml` 逐项覆盖。
//! 模型名、接口地址、每轮最大输出都在这里，代码里不写死（extending.md）。

use std::path::Path;

use serde::Deserialize;

const DEFAULTS: &str = include_str!("../../../assets/prompts/ai-defaults.toml");

#[derive(Clone, Debug, Deserialize)]
pub struct AiSettings {
    pub max_tool_calls: usize,
    pub tools_exclude: Vec<String>,
    /// 不执行、只记成"待确认"的工具（整理会话用 `[organize] confirm`；聊天为空）。
    #[serde(default)]
    pub hold: Vec<String>,
    /// 聊天里每张新卡当场提几条建议关系；0 = 不提。
    pub instant_suggest: usize,
    /// 当场建议的相似度下限（同时是关系的把握）。
    pub instant_suggest_min: f32,
    pub cache: CacheSettings,
    pub compact: CompactSettings,
    /// AI 走哪条连接：聊天和每日整理共用这一个选择（用不了就不用，不退到别的连接，见 connect.rs）。
    pub chat_backend: ChatBackend,
    pub effort: EffortSettings,
    pub claude_code: CliSettings,
    pub codex: CliSettings,
    pub gemini_cli: CliSettings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatBackend {
    /// 用密钥直接请求模型接口。
    #[default]
    Api,
    /// 经本机装的 Claude Code，用它自己的登录（claude_code/）。
    ClaudeCode,
    /// 经本机装的 Codex，用它自己的登录（codex/）。
    Codex,
    /// 经本机装的 Gemini CLI，用它自己的 Google 账号登录（gemini_cli/）。
    #[serde(rename = "gemini_cli")]
    GeminiCli,
    /// Gemini：OpenAI 兼容接口，密钥；地址和模型在 `[model.compat.gemini]`。
    #[serde(rename = "gemini")]
    Gemini,
    /// DeepSeek：OpenAI 兼容接口，密钥；地址和模型在 `[model.compat.deepseek]`。
    #[serde(rename = "deepseek")]
    DeepSeek,
}

impl ChatBackend {
    /// 设置页列的顺序。
    pub const ALL: [ChatBackend; 6] = [ChatBackend::Api, ChatBackend::ClaudeCode, ChatBackend::Codex, ChatBackend::GeminiCli, ChatBackend::Gemini, ChatBackend::DeepSeek];
    pub const COUNT: usize = Self::ALL.len();

    /// settings.toml 里的写法。
    pub fn name(self) -> &'static str {
        match self {
            ChatBackend::Api => "api",
            ChatBackend::ClaudeCode => "claude_code",
            ChatBackend::Codex => "codex",
            ChatBackend::GeminiCli => "gemini_cli",
            ChatBackend::Gemini => "gemini",
            ChatBackend::DeepSeek => "deepseek",
        }
    }

    /// 本机 CLI 那三条是哪一个；走密钥的三条是 None。
    pub fn local(self) -> Option<crate::Local> {
        match self {
            ChatBackend::Api | ChatBackend::Gemini | ChatBackend::DeepSeek => None,
            ChatBackend::ClaudeCode => Some(crate::Local::ClaudeCode),
            ChatBackend::Codex => Some(crate::Local::Codex),
            ChatBackend::GeminiCli => Some(crate::Local::Gemini),
        }
    }

    /// 走密钥的连接在 `providers::make` 里的名字；本机 CLI 不走 provider，是 None。
    pub fn remote(self) -> Option<&'static str> {
        match self {
            ChatBackend::Api => Some("claude"),
            ChatBackend::Gemini => Some("gemini"),
            ChatBackend::DeepSeek => Some("deepseek"),
            ChatBackend::ClaudeCode | ChatBackend::Codex | ChatBackend::GeminiCli => None,
        }
    }

    /// 密钥在凭据管理器里的账户名（`secret`）；每条走密钥的连接各存各的。
    pub fn account(self) -> Option<&'static str> {
        match self {
            ChatBackend::Api => Some(crate::secret::CLAUDE),
            ChatBackend::Gemini => Some(crate::secret::GEMINI),
            ChatBackend::DeepSeek => Some(crate::secret::DEEPSEEK),
            ChatBackend::ClaudeCode | ChatBackend::Codex | ChatBackend::GeminiCli => None,
        }
    }
}

/// 设置页能选的强度（三条连接共用）：`choices` 是传给各家的值，`labels` 是屏上的字。
#[derive(Clone, Debug, Deserialize)]
pub struct EffortSettings {
    pub choices: Vec<String>,
    pub labels: std::collections::BTreeMap<String, String>,
}

/// 一种本机 CLI 的设置：见 ai-defaults.toml `[ai.claude_code]`、`[ai.codex]`。
#[derive(Clone, Debug, Deserialize)]
pub struct CliSettings {
    /// CLI 的完整路径；空 = 自己找。
    pub command: String,
    /// 一整轮（含它自己的工具循环）的总时限，秒。
    pub timeout_secs: u64,
    /// 问"登录了吗"的子命令。
    pub login: Vec<String>,
    /// 设置页"去安装"打开的官方页面。
    pub install: String,
    /// 设置页"去登录"在终端里跑的子命令（接在程序名后面）。
    pub sign_in: Vec<String>,
    /// 设置页能选的模型（空串 = CLI 自己的默认）和显示名；只有 Codex 写（Claude Code 的在 `[model.claude]`）。
    #[serde(default)]
    pub choices: Vec<String>,
    #[serde(default)]
    pub labels: std::collections::BTreeMap<String, String>,
    /// 推理强度；只有 Codex 用（Claude Code 用 `[model.claude]` 各任务的 effort），空 = CLI 自己的默认。
    #[serde(default)]
    pub effort: String,
    /// 模型；只有 Codex 用（Claude Code 用 `[model.claude]` 各任务的模型），空 = CLI 自己的默认。
    #[serde(default)]
    pub model: String,
    /// 每次附加的命令行参数（Codex 用来关掉内置能力）。
    #[serde(default)]
    pub args: Vec<String>,
}

/// 长对话自动压缩（design/tokens.md 第 2 节）：见 ai-defaults.toml `[ai.compact]`。
#[derive(Clone, Debug, Deserialize)]
pub struct CompactSettings {
    /// 上一次请求的总输入（含缓存读写）超过它，下一轮开始前压缩。
    pub at_tokens: u64,
    /// 最近几轮原样留下（去掉思考块）。
    pub keep_turns: usize,
    /// 交给摘要模型的材料里，每个工具参数、工具结果最多留多少个字。
    pub clip_chars: usize,
}

/// 提示缓存（design/tokens.md 第 1 节）：见 ai-defaults.toml `[ai.cache]`。
#[derive(Clone, Debug, Deserialize)]
pub struct CacheSettings {
    /// "5m" 或 "1h"；两个断点用同一个值（长的在前的规则就不会违反）。
    pub ttl: String,
}

/// Claude 的连接设置：三种任务共用（见 ai-defaults.toml `[model.claude]`）。
#[derive(Clone, Debug, Deserialize)]
pub struct ClaudeConn {
    /// 设置面板里可选的模型。
    pub choices: Vec<String>,
    /// 模型在界面上的名字（快 / 均衡 / 强）：模型 ID → 名字；没写的直接显示 ID。ID 本身用户看不懂，不上屏。
    #[serde(default)]
    pub labels: std::collections::BTreeMap<String, String>,
    /// 系列名 → 密钥这条路请求里的模型 ID；没列的名字原样当 ID 用（老设置文件里写的完整 ID 照样能用）。
    #[serde(default)]
    pub ids: std::collections::BTreeMap<String, String>,
    pub base_url: String,
    pub api_version: String,
    #[serde(flatten)]
    pub limits: Limits,
}

/// 一次流式请求的三个时限，Claude 和 OpenAI 兼容各家共用（语义见 ai-defaults.toml `[model.claude]`）。
#[derive(Clone, Debug, Deserialize)]
pub struct Limits {
    /// 整个请求的总时限，秒。
    pub timeout_secs: u64,
    /// 发出请求后等响应头，秒。
    pub header_wait_secs: u64,
    /// 建立连接（含 TLS）的时限，秒。
    pub connect_timeout_secs: u64,
    /// 等待时每隔几秒醒来看取消。
    pub cancel_poll_secs: u64,
}

/// 一家 OpenAI 兼容接口（`/chat/completions`）的预设：见 ai-defaults.toml `[model.compat.<名>]`。加一家 = 加一段数据。
#[derive(Clone, Debug, Deserialize)]
pub struct CompatSettings {
    /// 接口根地址（后面接 `/chat/completions`）；不给用户看。
    pub base_url: String,
    /// 设置页可选的模型和它们的名字（模型名 → 名字）。
    pub choices: Vec<String>,
    #[serde(default)]
    pub labels: std::collections::BTreeMap<String, String>,
    pub task: CompatTasks,
    pub max_output_tokens: u32,
    #[serde(flatten)]
    pub limits: Limits,
}

/// 三种任务各用哪个模型。
#[derive(Clone, Debug, Deserialize)]
pub struct CompatTasks {
    pub chat: String,
    pub hard: String,
    pub routine: String,
}

impl CompatSettings {
    pub fn model(&self, task: Task) -> &str {
        match task {
            Task::Chat => &self.task.chat,
            Task::Hard => &self.task.hard,
            Task::Routine => &self.task.routine,
        }
    }
}

/// 一种任务用的模型和参数（design/tokens.md 第 5 节）。
#[derive(Clone, Debug, Deserialize)]
pub struct TaskModel {
    pub model: String,
    pub effort: String,
    pub max_output_tokens: u32,
    pub fallbacks: bool,
}

/// 任务只有三种，新的活归进其中之一，不新加种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    /// 聊天。
    Chat,
    /// 会改结构的判断（整理第二步）。
    Hard,
    /// 例行的活（整理第一步、压缩、要点）。
    Routine,
}

impl Task {
    /// 用量表 `ai_usage.task` 里的名字，也是 settings.toml `[model.claude.task.<名>]` 的键。
    pub fn name(self) -> &'static str {
        match self {
            Task::Chat => "chat",
            Task::Hard => "hard",
            Task::Routine => "routine",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct TaskModels {
    pub chat: TaskModel,
    pub hard: TaskModel,
    pub routine: TaskModel,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ClaudeSettings {
    #[serde(flatten)]
    pub conn: ClaudeConn,
    pub task: TaskModels,
}

impl ClaudeConn {
    /// 设置里存的模型（系列名或完整 ID）→ 请求里用的模型 ID。
    pub fn resolve(&self, model: &str) -> String {
        self.ids.get(model).cloned().unwrap_or_else(|| model.to_string())
    }

    /// 设置里存的模型 → 设置页上亮哪一项：老设置里的完整 ID 也认回它的系列。
    pub fn family(&self, model: &str) -> String {
        self.ids.iter().find(|(_, id)| *id == model).map_or_else(|| model.to_string(), |(f, _)| f.clone())
    }
}

impl ClaudeSettings {
    pub fn task(&self, task: Task) -> &TaskModel {
        match task {
            Task::Chat => &self.task.chat,
            Task::Hard => &self.task.hard,
            Task::Routine => &self.task.routine,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct OrganizeSettings {
    /// "HH:MM"；空 = 不自动整理。
    pub time: String,
    /// 设置页里"整理时间"能选的几个时刻；第一个是打开每日整理时的默认。
    pub times: Vec<String>,
    /// 整理时写卡的要点（给 search / list 用，tokens.md 第 6 节）；和隐藏联系分开开关。
    pub gist: bool,
    pub max_tool_calls: usize,
    pub tools_exclude: Vec<String>,
    /// 只记成"待确认"的命令。
    pub confirm: Vec<String>,
    pub pairs: PairSettings,
    pub topics: TopicSettings,
    pub hidden: HiddenSettings,
}

/// 隐藏联系：见 ai-defaults.toml `[organize.hidden]`。
#[derive(Clone, Debug, Deserialize)]
pub struct HiddenSettings {
    pub enabled: bool,
    pub concepts: usize,
    pub concept_min: f32,
    pub body_max: f32,
    pub per_card: usize,
    pub reason_chars: usize,
    pub body_chars: usize,
    pub batch: usize,
}

/// 去重、过时的候选：见 ai-defaults.toml `[organize.pairs]`。
#[derive(Clone, Debug, Deserialize)]
pub struct PairSettings {
    pub per_card: usize,
    pub dup_title: f64,
    pub dup_vector: f32,
}

/// 主题和旧主题对上号：见 ai-defaults.toml `[organize.topics]`。
#[derive(Clone, Debug, Deserialize)]
pub struct TopicSettings {
    pub keep: f64,
    pub rewrite: f64,
}

/// 多层枢纽：见 ai-defaults.toml `[pivot]`。
#[derive(Clone, Debug, Deserialize)]
pub struct PivotSettings {
    pub frame: usize,
    pub split_at: usize,
    pub screen: usize,
    pub min_size: usize,
    pub hub_share: f64,
    pub hub_min: usize,
    pub top_min: usize,
    pub resolution: f64,
    pub confirmed: f64,
    pub suggested: f64,
    pub suggested_min: f32,
    pub same_topic: f64,
}

impl OrganizeSettings {
    /// 每天整理的时刻，从 0 点起的分钟数；没开返回 None。
    pub fn minute(&self) -> Option<u32> {
        parse_time(&self.time)
    }
}

fn parse_time(t: &str) -> Option<u32> {
    let (h, m) = t.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub ai: AiSettings,
    pub claude: ClaudeSettings,
    /// OpenAI 兼容各家的预设（名字 → 预设）。
    pub compat: std::collections::BTreeMap<String, CompatSettings>,
    pub organize: OrganizeSettings,
    pub pivot: PivotSettings,
}

impl Settings {
    /// 读知识库文件夹里的 `settings.toml`（没有就全用默认；vault 为 None 只用默认）。
    pub fn load(vault: Option<&Path>) -> Result<Settings, String> {
        let all = kb_settings::load(DEFAULTS, vault)?;
        #[derive(Deserialize)]
        struct Models {
            claude: ClaudeSettings,
            compat: std::collections::BTreeMap<String, CompatSettings>,
        }
        #[derive(Deserialize)]
        struct File {
            ai: AiSettings,
            model: Models,
            organize: OrganizeSettings,
            pivot: PivotSettings,
        }
        let f: File = toml::Value::Table(all).try_into().map_err(|e| format!("settings.toml 的 AI 设置不对：{e}"))?;
        if !f.organize.time.is_empty() && f.organize.minute().is_none() {
            return Err(format!("settings.toml 的 [organize] time 要写成 HH:MM：{}", f.organize.time));
        }
        Ok(Settings { ai: f.ai, claude: f.model.claude, compat: f.model.compat, organize: f.organize, pivot: f.pivot })
    }

    /// 把选中的模型写进知识库的 `settings.toml`（其余原样保留；注释会丢）：Codex 三种任务共用 `[ai.codex] model`，
    /// OpenAI 兼容各家写 `[model.compat.<名>.task] <任务>`，Claude 两条写 `[model.claude.task.<任务>] model`。界面只给聊天和例行活两个选择，`hard` 只在文件里改。
    pub fn save_model(vault: &Path, backend: ChatBackend, task: Task, model: &str) -> Result<(), String> {
        let v = toml::Value::String(model.into());
        match backend {
            ChatBackend::Codex => kb_settings::set(vault, &["ai", "codex", "model"], v),
            ChatBackend::GeminiCli => kb_settings::set(vault, &["ai", "gemini_cli", "model"], v),
            ChatBackend::DeepSeek | ChatBackend::Gemini => kb_settings::set(vault, &["model", "compat", backend.name(), "task", task.name()], v),
            ChatBackend::Api | ChatBackend::ClaudeCode => kb_settings::set(vault, &["model", "claude", "task", task.name(), "model"], v),
        }
    }

    /// 同上，写聊天的强度（Codex 的 `[ai.codex] effort`，或聊天任务的 `effort`）。
    pub fn save_effort(vault: &Path, backend: ChatBackend, effort: &str) -> Result<(), String> {
        let v = toml::Value::String(effort.into());
        match backend {
            ChatBackend::Codex => kb_settings::set(vault, &["ai", "codex", "effort"], v),
            ChatBackend::DeepSeek | ChatBackend::Gemini | ChatBackend::GeminiCli => Err(format!("{} 没有强度可选", backend.name())),
            ChatBackend::Api | ChatBackend::ClaudeCode => kb_settings::set(vault, &["model", "claude", "task", "chat", "effort"], v),
        }
    }

    /// 把聊天走哪条路写进知识库的 `settings.toml`。
    pub fn save_backend(vault: &Path, backend: ChatBackend) -> Result<(), String> {
        kb_settings::set(vault, &["ai", "chat_backend"], toml::Value::String(backend.name().into()))
    }

    /// 把每日整理的时刻（"HH:MM"，空 = 关）写进知识库的 `settings.toml`。设置的键名只在本文件里，界面不用知道。
    pub fn save_organize(vault: &Path, time: &str) -> Result<(), String> {
        if !time.is_empty() && parse_time(time).is_none() {
            return Err(format!("整理时刻要写成 HH:MM：{time}"));
        }
        kb_settings::set(vault, &["organize", "time"], toml::Value::String(time.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OpenAI 兼容各家的任务模型直接写进 `[model.compat.<name>.task]`（不套 `.model`），写完能通过 `Settings::load` 读回。
    #[test]
    fn compat_save_model_round_trips() {
        let dir = std::env::temp_dir().join(format!("kb-ai-settings-compat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        Settings::save_model(&dir, ChatBackend::Gemini, Task::Chat, "gemini-2.5-pro").unwrap();
        Settings::save_model(&dir, ChatBackend::Gemini, Task::Routine, "gemini-2.5-flash").unwrap();
        Settings::save_model(&dir, ChatBackend::DeepSeek, Task::Chat, "deepseek-reasoner").unwrap();
        Settings::save_model(&dir, ChatBackend::DeepSeek, Task::Routine, "deepseek-chat").unwrap();

        let s = Settings::load(Some(&dir)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(s.compat["gemini"].model(Task::Chat), "gemini-2.5-pro");
        assert_eq!(s.compat["gemini"].model(Task::Routine), "gemini-2.5-flash");
        assert_eq!(s.compat["deepseek"].model(Task::Chat), "deepseek-reasoner");
        assert_eq!(s.compat["deepseek"].model(Task::Routine), "deepseek-chat");
    }
}
