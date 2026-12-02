//! `kb <知识库> chat "一句话" [--model claude]`：不开界面跑一轮 AI 对话，在终端打印文字、工具调用和结束状态。
//! 默认用假模型（不联网）；`--model claude` 才走真 API，没有密钥就打印一行状态。
//! `--model claude-code` / `--model codex` 走本机装的 Claude Code / Codex（用它自己的登录，模型取设置里的）。`--session <id>` 接着一个会话说。

use std::{io::Write, path::Path, sync::Arc};

use kb_ai::{providers, Chat, SessionEvent, Settings, Task};
use kb_command::Engine;

pub fn run(vault: &Path, engine: Arc<Engine>, args: &[String]) -> Result<(), String> {
    let mut model = "fake".to_string();
    let mut session = None;
    let mut words = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--model" {
            model = it.next().ok_or("--model 后面要写模型名")?.clone();
        } else if a == "--session" {
            let id = it.next().ok_or("--session 后面要写会话 id")?;
            session = Some(id.parse().map_err(|_| format!("不是会话 id：{id}"))?);
        } else {
            words.push(a.as_str());
        }
    }
    let text = words.join(" ");
    if text.trim().is_empty() {
        return Err("用法：kb <知识库文件夹> chat \"一句话\" [--model claude]".into());
    }
    let settings = Settings::load(Some(vault))?;
    // 本机 CLI 起的 kb-mcp 要经管道回到本进程写库，这一轮里开着它。
    let mut _pipe = None;
    let chat = if let Some(kind) = crate::local(&model) {
        let owner = engine.clone();
        _pipe = Some(kb_bridge::serve(vault, move |call| kb_bridge::answer(&owner, &call, None).reply)?);
        Chat::local(kind, engine, vault, &settings)?
    } else {
        let provider = providers::make(&model, &settings, Task::Chat).ok_or_else(|| format!("没有这个模型：{model}"))?;
        let compactor = providers::make(&model, &settings, Task::Routine).ok_or_else(|| format!("没有这个模型：{model}"))?;
        Chat::new(engine, Arc::from(provider), Arc::from(compactor), &settings)?
    };
    let chat = Arc::new(chat);
    let session = match session {
        Some(id) => id,
        None => chat.new_session(&text.chars().take(20).collect::<String>())?,
    };
    println!("[会话] {session}");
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
            SessionEvent::Action(ops) => println!("[动作] {} 个操作，可一起撤销：{}", ops.len(), ops.join(" ")),
            SessionEvent::Done(status) => {
                println!("\n[状态] {status}");
                break;
            }
        }
    }
    Ok(())
}
