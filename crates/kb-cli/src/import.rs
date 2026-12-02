//! `kb <知识库> import <路径> [<路径> ...]`：把库外的文件、文件夹、Obsidian 库导入成收集盒里的卡（design/inbox.md 第 5 节）。
//! 和界面是同一个函数 `kb_import::run`；命令行没有命令线程，批次直接交给命令层。进度一批一行，打在 stderr。

use std::{path::{Path, PathBuf}, sync::Arc};

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Status, Store};
use kb_import::{Cancel, Event, Job};

pub fn run(vault: &Path, store: Arc<dyn Store>, engine: &Engine, args: &[String]) -> Result<(), String> {
    if args.is_empty() {
        return Err("用法：kb <知识库文件夹> import <文件或文件夹> [...]".into());
    }
    let job = Job { store, sources: args.iter().map(PathBuf::from).collect(), status: Status::Confirmed, settings: kb_import::Settings::load(Some(vault))? };
    let mut submit = |args, op| engine.exec("batch", args, &Ctx { op, ..Ctx::new(Actor::Cli) }).map_err(|e| e.to_string());
    let report = kb_import::run(&job, &mut submit, &Cancel::default(), &mut |e| {
        if let Event::Progress { done, total } = e {
            eprintln!("导入 {done} / {total}");
        }
    })?;
    println!("新建 {}，已有跳过 {}，读不了 {}", report.created, report.skipped, report.failures.len());
    report.failed.map_or(Ok(()), Err)
}
