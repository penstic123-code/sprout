//! AI 连接的一张表：选择条上的五档（名字、状态点、悬停名）和选中那条还缺的那一步。选择条、下面那颗按钮、点击都从这里取，页上不为哪条连接单写。

use kb_ai::{ChatBackend, State};

use crate::ai::AiInfo;

/// 选择条上的顺序。
pub const CONNS: [ChatBackend; ChatBackend::COUNT] = [
    ChatBackend::ClaudeCode,
    ChatBackend::Codex,
    ChatBackend::GeminiCli,
    ChatBackend::Api,
    ChatBackend::Gemini,
    ChatBackend::DeepSeek,
];

pub fn name(b: ChatBackend) -> &'static str {
    match b {
        ChatBackend::ClaudeCode => "Claude Code",
        ChatBackend::Codex => "Codex",
        ChatBackend::GeminiCli => "AGY",
        ChatBackend::Api => "密钥",
        ChatBackend::Gemini => "Gemini",
        ChatBackend::DeepSeek => "DeepSeek",
    }
}

/// 状态的字（悬停名）和那一档的小点（主题部件）：好了是绿点，其余是灰点。
pub fn status(b: ChatBackend, s: State) -> (&'static str, &'static str) {
    let word = match (b.local(), s) {
        (None, State::Ready) => "有密钥",
        (None, _) => "没有密钥",
        (Some(_), State::Ready) => "已登录",
        (Some(_), State::Checking) => "检查中",
        (Some(_), State::NoPipe) => "不可用",
        (Some(_), State::NoLogin) => "未登录",
        (Some(_), State::Missing) => "没装",
    };
    (word, if s == State::Ready { "segmented_dot_ready" } else { "segmented_dot" })
}

/// 选中的连接还缺的那一步（下面那一行唯一的控件）。
#[derive(Clone, Copy, PartialEq)]
pub enum Fix {
    Install,
    SignIn,
    /// 没有密钥，或正在换（再点一下选中的"密钥"档）：输入框。
    Key,
}

impl Fix {
    /// 这一行左边的字：只有密钥的输入框要名字。
    pub fn label(self) -> &'static str {
        if self == Fix::Key { "密钥" } else { "" }
    }
}

pub fn fix(ai: &AiInfo, key_open: bool) -> Option<Fix> {
    let b = ai.conns.chosen;
    match (b.local(), ai.conns.state(b)) {
        (None, _) => (key_open || ai.key_tail.is_none()).then_some(Fix::Key),
        (Some(_), State::Missing) => Some(Fix::Install),
        (Some(_), State::NoLogin) => Some(Fix::SignIn),
        _ => None,
    }
}
