//! 模型接入注册表：加一个模型 = 在 `providers/` 新建一个文件 + 在 `make` 里加一行（extending.md）。

use crate::{provider::ModelProvider, settings::Settings};

mod claude;
mod fake;
mod fake_organize;
mod sse;
#[cfg(test)]
mod claude_tests;

pub use fake::{call, text, Fake};
pub use fake_organize::FakeOrganize;

/// 按名字造一个 provider；名字不认识返回 `None`。
pub fn make(name: &str, settings: &Settings) -> Option<Box<dyn ModelProvider>> {
    Some(match name {
        "claude" => Box::new(claude::Claude::new(settings.claude.clone(), settings.ai.cache.ttl.clone())),
        "fake" => Box::new(Fake::demo()),
        "fake-draw" => Box::new(Fake::draw()),
        "fake-organize" => Box::new(FakeOrganize),
        _ => return None,
    })
}
