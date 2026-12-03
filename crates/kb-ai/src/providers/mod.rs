//! 模型接入注册表：加一个模型 = 在 `providers/` 新建一个文件 + 在 `make` 里加一行（extending.md）。

use crate::{
    provider::ModelProvider,
    settings::{Settings, Task},
};

mod claude;
mod fake;
mod fake_organize;
mod sse;
#[cfg(test)]
mod claude_tests;

pub use fake::{call, text, Fake};
pub use fake_organize::FakeOrganize;

/// 密钥那条路的 Claude 接入；`task` 决定用设置里哪一种任务的模型。
pub fn claude(settings: &Settings, task: Task) -> Box<dyn ModelProvider> {
    let mut model = settings.claude.task(task).clone();
    model.model = settings.claude.conn.resolve(&model.model);
    Box::new(claude::Claude::new(settings.claude.conn.clone(), model, settings.ai.cache.ttl.clone()))
}

/// 按名字造一个 provider；名字不认识返回 `None`；假模型（fake*）只给 `--fake` 和测试。`task` 决定 Claude 用哪种任务的模型（假模型不分）。
pub fn make(name: &str, settings: &Settings, task: Task) -> Option<Box<dyn ModelProvider>> {
    Some(match name {
        "claude" => claude(settings, task),
        "fake" => Box::new(Fake::demo()),
        "fake-draw" => Box::new(Fake::draw()),
        "fake-organize" => Box::new(FakeOrganize),
        _ => return None,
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
}
