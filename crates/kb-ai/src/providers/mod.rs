//! 模型接入注册表：加一个模型 = 在 `providers/` 新建一个文件 + 在 `make` 里加一行（extending.md）。

use crate::{
    provider::ModelProvider,
    settings::{ChatBackend, Settings, Task},
};

mod claude;
mod fake;
mod fake_organize;
mod http;
mod openai;
mod sse;
#[cfg(test)]
mod claude_tests;
#[cfg(test)]
mod openai_tests;

pub use fake::{call, text, Fake};
pub use fake_organize::FakeOrganize;

/// 密钥那条路的 Claude 接入；`task` 决定用设置里哪一种任务的模型。
pub fn claude(settings: &Settings, task: Task) -> Box<dyn ModelProvider> {
    let mut model = settings.claude.task(task).clone();
    model.model = settings.claude.conn.resolve(&model.model);
    Box::new(claude::Claude::new(settings.claude.conn.clone(), model, settings.ai.cache.ttl.clone()))
}

/// 按名字造一个 provider：`claude`、假模型，或设置里 `[model.compat.<名>]` 的一家 OpenAI 兼容预设（要有对应的连接和密钥账户）。认不得的名字返回 `None`；假模型（fake*）只给 `--fake` 和测试。`task` 决定 Claude 用哪种任务的模型（假模型不分）。
pub fn make(name: &str, settings: &Settings, task: Task) -> Option<Box<dyn ModelProvider>> {
    Some(match name {
        "claude" => claude(settings, task),
        "fake" => Box::new(Fake::demo()),
        "fake-draw" => Box::new(Fake::draw()),
        "fake-organize" => Box::new(FakeOrganize),
        _ => {
            let preset = settings.compat.get(name)?;
            let account = ChatBackend::ALL.into_iter().find(|b| b.remote() == Some(name))?.account()?;
            Box::new(openai::Compat::new(name, preset, task, account))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每种任务造出来的 Claude 用的是设置里那一种任务的模型名（不联网，只看名字）。
    #[test]
    fn each_task_gets_its_own_model() {
        let s = Settings::load(None).unwrap();
        let model = |t| make("claude", &s, t).unwrap().model().to_string();
        assert_eq!((model(Task::Chat), model(Task::Hard), model(Task::Routine)), ("claude-sonnet-5-5".into(), "claude-opus-5-5".into(), "claude-haiku-5-5".into()));
    }

    /// Gemini 与 DeepSeek 预设均能通过 `providers::make` 构造，并取到对应任务的默认模型。
    #[test]
    fn compat_presets_build_for_each_task() {
        let s = Settings::load(None).unwrap();
        let gemini = |t| make("gemini", &s, t).unwrap().model().to_string();
        assert_eq!((gemini(Task::Chat), gemini(Task::Hard), gemini(Task::Routine)), ("gemini-2.5-flash".into(), "gemini-2.5-pro".into(), "gemini-2.5-flash".into()));
        let deepseek = |t| make("deepseek", &s, t).unwrap().model().to_string();
        assert_eq!((deepseek(Task::Chat), deepseek(Task::Hard), deepseek(Task::Routine)), ("deepseek-chat".into(), "deepseek-reasoner".into(), "deepseek-chat".into()));
    }
}
