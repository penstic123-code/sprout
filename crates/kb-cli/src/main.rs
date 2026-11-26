//! 命令行：`kb <知识库文件夹> [命令 [名=值 ...]]`，走和界面、AI 同一套命令层（plan.md 4）。
//! 值能当 JSON 读就当 JSON（数字、数组），否则当文字；整个参数也可以是一个 JSON 对象。
//! 不写命令就列出所有命令和参数格式。`organize [--model claude]` 立刻跑一次每日整理。
//! `pivots [--json]` 导出多层枢纽（space.md 交换格式）。假库用 `cargo run -p kb-cli --example synth` 生成。`chat "一句话" [--model claude]` 跑一轮 AI 对话（默认假模型）。
//! `usage [--days N]` 按任务、模型汇总模型用量。
//! `import <路径> ...` 导入库外的文件、文件夹、Obsidian 库（kb-import）。
//! `export <目录> [--notes] [--boards]` 导出成库外的 Markdown 文件夹和 JSON Canvas（kb-import 的 export）。
//! `kb key set` / `kb key clear`：存 / 清 API 密钥（Windows 凭据管理器，不属于某个知识库，所以不写文件夹）。

use std::{path::Path, process::ExitCode, sync::Arc};

mod chat;
mod export;
mod help;
mod import;
mod key;
mod organize;
mod pivots;
mod usage;

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use kb_store::Vault;
use serde_json::{json, Map, Value};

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
    let vault = argv.first().ok_or("用法：kb <知识库文件夹> [命令 [名=值 ...]]")?;
    let dir = Path::new(vault);
    let store = Arc::new(Vault::open(dir).map_err(|e| e.to_string())?);
    let command = argv.get(1).map(String::as_str);
    // 用量表不经命令层（不是命令，只读汇总）。
    if command == Some("usage") {
        return usage::run(dir, &store, &argv[2..]);
    }
    // 混合检索只接给用得上它的 chat 和 search：别的一次性命令不必去加载模型、补算向量（进程马上就退出）。
    // 模型在后台加载，没好之前只用全文。
    let real_organize = command == Some("organize") && argv.iter().any(|a| a == "claude");
    if matches!(command, Some("chat" | "search")) || real_organize {
        kb_retrieval::attach(store.clone(), dir);
    }
    let engine = Arc::new(Engine::new(store.clone(), kb_command::Settings::load(Some(dir))?));
    match command {
        Some("chat") => chat::run(dir, engine, &argv[2..]),
        Some("organize") => organize::run(dir, engine, &argv[2..]),
        Some("pivots") => pivots::run(dir, engine, &argv[2..]),
        Some("import") => import::run(dir, store, &engine, &argv[2..]),
        Some("export") => export::run(dir, store, &engine, &argv[2..]),
        None => {
            print!("{}", help::text(&engine.commands()));
            Ok(())
        }
        Some(name) => {
            let out = engine.exec(name, parse_args(&argv[2..])?, &Ctx::new(Actor::Cli)).map_err(|e| e.to_string())?;
            println!("{}", serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?);
            Ok(())
        }
    }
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
