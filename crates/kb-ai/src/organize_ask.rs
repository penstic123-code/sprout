//! 整理里不带工具的一次 routine 请求：发一段材料、收整段回复、记用量。写概念（organize_concepts.rs）和判断隐藏联系（organize_hidden.rs）共用。

use std::sync::atomic::AtomicBool;

use kb_domain::{Block, Id, Role, Store, Usage};

use crate::{
    provider::{ModelError, ModelEvent, ModelProvider, TurnRequest},
    settings::Task,
};

pub(crate) fn ask(store: &dyn Store, provider: &dyn ModelProvider, system: &str, material: String, session: Id, cancel: &AtomicBool) -> Result<String, ModelError> {
    let req = TurnRequest { system: system.into(), tools: Vec::new(), history: vec![(Role::User, vec![Block::Text { text: material }])] };
    let (mut reply, mut used) = (String::new(), None);
    let done = provider.stream(&req, cancel, &mut |ev| match ev {
        ModelEvent::Text(t) => reply.push_str(&t),
        ModelEvent::Usage(t) => used = Some(t),
        ModelEvent::Block(_) => {}
    });
    if let Some(tokens) = used {
        // 用量丢了就丢了（ownership.md），不为它中断。
        let usage = Usage { session, task: Task::Routine.name().into(), model: provider.model().into(), tokens };
        if let Err(e) = store.add_usage(usage) {
            eprintln!("add_usage failed: {e}");
        }
    }
    done.map(|_| reply)
}
