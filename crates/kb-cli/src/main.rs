//! 命令行：`kb <知识库文件夹> [命令 [名=值 ...]]`，走和界面、AI 同一套命令层（plan.md 4）。
//! 值能当 JSON 读就当 JSON（数字、数组），否则当文字；整个参数也可以是一个 JSON 对象。
//! 不写命令就列出所有命令和参数格式。`chat "一句话" [--model claude]` 跑一轮 AI 对话（默认假模型）。
//! `kb key set` / `kb key clear`：存 / 清 API 密钥（Windows 凭据管理器，不属于某个知识库，所以不写文件夹）。

use std::{path::Path, process::ExitCode, sync::Arc};

mod chat;
mod key;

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
    let store = Arc::new(Vault::open(Path::new(vault)).map_err(|e| e.to_string())?);
    // 混合检索：search 和 AI 读到的检索结果走它；模型在后台加载，没好之前只用全文。
    store.set_retriever(kb_retrieval::start(store.clone(), kb_retrieval::Settings::load(Path::new(vault))?));
    let engine = Arc::new(Engine::new(store));
    if argv.get(1).map(String::as_str) == Some("chat") {
        return chat::run(Path::new(vault), engine, &argv[2..]);
    }
    let out = match argv.get(1) {
        None => Value::Object(engine.commands().into_iter().map(|(k, v)| (k.to_string(), v)).collect()),
        Some(name) => engine.exec(name, parse_args(&argv[2..])?, &Ctx::new(Actor::Cli)).map_err(|e| e.to_string())?,
    };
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
