//! `kb <知识库> chat "一句话" [--model claude]`：不开界面跑一轮 AI 对话，在终端打印文字、工具调用和结束状态。
//! 默认用假模型（不联网）；`--model claude` 才走真 API，没有密钥就打印一行状态。

use std::{io::Write, path::Path, sync::Arc};

use kb_ai::{providers, Chat, SessionEvent, Settings, Task};
use kb_command::Engine;

pub fn run(vault: &Path, engine: Arc<Engine>, args: &[String]) -> Result<(), String> {
    let mut model = "fake".to_string();
    let mut words = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--model" {
            model = it.next().ok_or("--model 后面要写模型名")?.clone();
        } else {
            words.push(a.as_str());
        }
    }
    let text = words.join(" ");
    if text.trim().is_empty() {
        return Err("用法：kb <知识库文件夹> chat \"一句话\" [--model claude]".into());
    }
    let settings = Settings::load(Some(vault))?;
    let provider = providers::make(&model, &settings, Task::Chat).ok_or_else(|| format!("没有这个模型：{model}"))?;
    let compactor = providers::make(&model, &settings, Task::Routine).ok_or_else(|| format!("没有这个模型：{model}"))?;
    let chat = Arc::new(Chat::new(engine, Arc::from(provider), Arc::from(compactor), &settings)?);
    let session = chat.new_session(&text.chars().take(20).collect::<String>())?;
    let handle = chat.start(session, None, text, Default::default(), Arc::new(|| {}));
    for ev in handle.events.iter() {
        match ev {
            SessionEvent::Text(t) => {
                print!("{t}");
                let _ = std::io::stdout().flush();
            }
            SessionEvent::ToolCall { name, input, .. } => println!("\n[工具] {name} {input}"),
            SessionEvent::ToolResult { output, is_error, .. } => println!("[{}] {output}", if is_error { "错误" } else { "结果" }),
            SessionEvent::Canvas { canvas_id, rev } => println!("[白板] {canvas_id} 版本 {rev}"),
            SessionEvent::DemoStep { title, cards, .. } => println!("[演示] {title}（{} 张）", cards.len()),
            SessionEvent::Component { component_id, rev, kind } => println!("[{kind}] {component_id} 版本 {rev}"),
            SessionEvent::Action(ops) => println!("[动作] {} 个操作，可一起撤销", ops.len()),
            SessionEvent::Done(status) => {
                println!("\n[状态] {status}");
                break;
            }
        }
    }
    Ok(())
}
