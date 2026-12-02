//! 整理里不带工具的一次 routine 请求：发一段材料、收整段回复、记用量。写概念（organize_concepts.rs）和判断隐藏联系（organize_hidden.rs）共用。

use std::sync::atomic::AtomicBool;

use kb_domain::{Id, Store, Usage};

use crate::{
    provider::{ask_text, ModelError, ModelProvider},
    settings::Task,
};

pub(crate) fn ask(store: &dyn Store, provider: &dyn ModelProvider, system: &str, material: String, session: Id, cancel: &AtomicBool) -> Result<String, ModelError> {
    let (reply, used) = ask_text(provider, system, material, cancel)?;
    if let Some(tokens) = used {
        // 用量丢了就丢了（ownership.md），不为它中断。
        let usage = Usage { session, task: Task::Routine.name().into(), model: provider.model().into(), tokens };
        if let Err(e) = store.add_usage(usage) {
            eprintln!("add_usage failed: {e}");
        }
    }
    Ok(reply)
}
