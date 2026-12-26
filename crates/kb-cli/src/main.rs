//! 命令行：`kb <知识库文件夹> [命令 [名=值 ...]]`，走和界面、AI 同一套命令层（plan.md 4）。
//! 值能当 JSON 读就当 JSON（数字、数组），否则当文字；整个参数也可以是一个 JSON 对象。
//! 不写命令就列出所有命令和参数格式。`organize [--model claude]` 立刻跑一次每日整理。
//! `pivots [--json]` 导出多层枢纽（space.md 交换格式）。假库用 `cargo run -p kb-cli --example synth` 生成。`chat "一句话" [--model claude]` 跑一轮 AI 对话（默认假模型）。
//! `here` 打印用户在软件里正看着什么（给 AI 客户端的发话钩子，design/commands.md 4.5）。
//! `usage [--days N]` 按任务、模型汇总模型用量。
//! `import <路径> ...` 导入库外的文件、文件夹、Obsidian 库（kb-import）。
//! `export <目录> [--notes] [--boards]` 导出成库外的 Markdown 文件夹和 JSON Canvas（kb-import 的 export）。
//! `backup <备份.zip>` 备份整个库（笔记、附件、设置、一致的 SQLite 副本）；`kb restore <备份.zip> <新文件夹>` 恢复成新文件夹。
//! `tutorial` 在空文件夹里生成教程库（design/tutorial.md）。
//! `kb key set` / `kb key clear`：存 / 清 API 密钥（Windows 凭据管理器，不属于某个知识库，所以不写文件夹）。
//! 程序开着这个库时，命令调用经本机管道转发给程序执行（kb-bridge，界面马上看到、进同一份撤销）；
//! chat、organize、pivots、import、export、backup、usage 要本进程拿着库，程序开着时请在程序里做或先关掉程序。

use std::{path::Path, process::ExitCode};

mod backup;
mod chat;
mod export;
mod help;
mod here;
mod import;
mod key;
mod organize;
mod pivots;
mod usage;

use kb_bridge::{Call, Link};
use kb_domain::Actor;
use serde_json::{json, Map, Value};

/// `--model` 的名字是不是一种本机 CLI（chat、organize 共用）。
fn local(model: &str) -> Option<kb_ai::Local> {
    match model {
        "claude-code" => Some(kb_ai::Local::ClaudeCode),
        "codex" => Some(kb_ai::Local::Codex),
        "gemini-cli" | "gemini_cli" => Some(kb_ai::Local::Gemini),
        _ => None,
    }
}

fn parse_args(raw: &[String]) -> Result<Value, String> {
    if let [one] = raw {
        if one.starts_with('{') {
            return serde_json::from_str(one).map_err(|e| format!("JSON 不对：{e}"));
        }
    }
    let mut m = Map::new();
    for kv in raw {
        let (k, v) = kv.split_once('=').ok_or_else(|| format!("参数要写成 名=值：{kv}"))?;
        m.insert(k.into(), serde_json::from_str(v).unwrap_or_else(|_| json!(v)));
    }
    Ok(Value::Object(m))
}

fn run() -> Result<(), String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.first().map(String::as_str) == Some("key") {
        return key::run(&argv[1..]);
    }
    if argv.first().map(String::as_str) == Some("restore") {
        return backup::restore(&argv[1..]);
    }
    let vault = argv.first().ok_or("用法：kb <知识库文件夹> [命令 [名=值 ...]]")?;
    let dir = Path::new(vault);
    if argv.get(1).map(String::as_str) == Some("here") {
        here::run(dir);
        return Ok(());
    }
    if argv.get(1).map(String::as_str) == Some("tutorial") {
        kb_tutorial::check_empty(dir)?;
    }
    let Some(command) = argv.get(1).map(String::as_str) else {
        print!("{}", help::text(&kb_command::commands()));
        return Ok(());
    };
    // 混合检索只接给用得上它的 chat、search 与非 fake 的 organize：别的一次性命令不必去加载模型、补算向量（进程马上就退出）。
    // 模型在后台加载，没好之前只用全文。转发给程序时用程序自己接好的检索。
    let rest = &argv[2..];
    let organize_model = rest
        .windows(2)
        .find(|w| w[0] == "--model")
        .map(|w| w[1].as_str())
        .or_else(|| rest.iter().find_map(|a| a.strip_prefix("--model=")));
    let real_organize = command == "organize" && !matches!(organize_model, Some("fake" | "fake-organize"));
    let retrieve = matches!(command, "chat" | "search") || real_organize;
    let folder = dir.to_path_buf();
    let link = Link::new(dir, false, move |v| {
        if retrieve {
            kb_retrieval::attach(v.clone(), &folder);
        }
    })?;
    if matches!(command, "usage" | "chat" | "organize" | "pivots" | "import" | "export" | "backup" | "tutorial") {
        let own = link.local()?.ok_or_else(|| format!("程序开着这个知识库：{command} 请在程序里做，或者先关掉程序"))?;
        let (store, engine) = (own.vault, own.engine);
        return match command {
            // 用量表不经命令层（不是命令，只读汇总）。
            "usage" => usage::run(dir, &store, rest),
            "chat" => chat::run(dir, engine, rest),
            "organize" => organize::run(dir, engine, rest),
            "pivots" => pivots::run(dir, engine, rest),
            "import" => import::run(dir, store, &engine, rest),
            "backup" => backup::run(dir, &store, rest),
            "tutorial" => kb_tutorial::run(&engine).map(|s| println!("{s}")),
            _ => export::run(dir, store, &engine, rest),
        };
    }
    let out = link.call(&Call { name: command.into(), args: parse_args(rest)?, actor: Actor::Cli, text: false, turn: None })?;
    println!("{}", serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?);
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
