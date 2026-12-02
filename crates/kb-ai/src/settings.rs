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
    pub claude_code: CliSettings,
    pub codex: CliSettings,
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
}

impl ChatBackend {
    /// 设置页列的顺序。
    pub const ALL: [ChatBackend; 3] = [ChatBackend::Api, ChatBackend::ClaudeCode, ChatBackend::Codex];

    /// settings.toml 里的写法。
    fn name(self) -> &'static str {
        match self {
            ChatBackend::Api => "api",
            ChatBackend::ClaudeCode => "claude_code",
            ChatBackend::Codex => "codex",
        }
    }

    /// 本机 CLI 那两条是哪一个；密钥那条是 None。
    pub fn local(self) -> Option<crate::Local> {
        match self {
            ChatBackend::Api => None,
            ChatBackend::ClaudeCode => Some(crate::Local::ClaudeCode),
            ChatBackend::Codex => Some(crate::Local::Codex),
        }
    }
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
    pub base_url: String,
    pub api_version: String,
    pub timeout_secs: u64,
    pub header_wait_secs: u64,
    /// 建立连接（含 TLS）的时限，秒。
    pub connect_timeout_secs: u64,
    pub cancel_poll_secs: u64,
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
        Ok(Settings { ai: f.ai, claude: f.model.claude, organize: f.organize, pivot: f.pivot })
    }

    /// 把选中的 Claude 模型写进知识库的 `settings.toml`（只改 `[model.claude.task.<任务>] model` 这一项，其余原样保留；注释会丢）。
    /// 界面只给聊天和例行活两个选择，`hard` 只在文件里改。
    pub fn save_model(vault: &Path, task: Task, model: &str) -> Result<(), String> {
        kb_settings::set(vault, &["model", "claude", "task", task.name(), "model"], toml::Value::String(model.into()))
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
