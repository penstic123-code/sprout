//! `kb <知识库> organize [--model claude]`：立刻跑一次每日整理，打印摘要和统计。
//! 默认用整理用的假模型（不联网）；`--model claude` 才走真 API，`--model claude-code` / `--model codex` 走本机 Claude Code / Codex（用它自己的登录）。整轮的操作 id 打印出来，方便用 `undo` 倒着撤。

use std::{path::Path, sync::Arc};

use kb_ai::{organize_with, providers, Models, Settings, Task};
use kb_command::Engine;

pub fn run(vault: &Path, engine: Arc<Engine>, args: &[String]) -> Result<(), String> {
    let model = match args {
        [] => "fake-organize",
        [flag, name] if flag == "--model" => if name == "fake" { "fake-organize" } else { name },
        _ => return Err("用法：kb <知识库文件夹> organize [--model claude]".into()),
    };
    let settings = Settings::load(Some(vault))?;
    let make = |task| providers::make(model, &settings, task).map(Arc::from).ok_or_else(|| format!("没有这个模型：{model}"));
    // 本机 CLI 起的 kb-mcp 要经管道回到本进程写库，整理这一轮里开着它（和 chat 一样）。
    let mut _pipe = None;
    let models = if let Some(kind) = crate::local(model) {
        let owner = engine.clone();
        _pipe = Some(kb_bridge::serve(vault, move |call| kb_bridge::answer(&owner, &call, None).reply)?);
        Models::Local(kind)
    } else { Models::Api { routine: make(Task::Routine)?, hard: make(Task::Hard)? } };
    let r = organize_with(engine, models, &settings, vault, &std::sync::atomic::AtomicBool::new(false), &mut |_| {})?;
    println!("{}\n[状态] {}  转正 {} 张，提议 {} 条关系，{} 个操作（倒着撤销：{}）", r.summary, r.status, r.confirmed, r.suggested, r.ops.len(), r.ops.iter().rev().cloned().collect::<Vec<_>>().join(" "));
    Ok(())
}
