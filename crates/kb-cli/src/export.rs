//! `kb <知识库> export <目录> [--notes] [--boards]`：把知识库导出成库外的 Markdown 文件夹和 JSON Canvas（design/export.md）。
//! 两个开关都不写 = 都导。和设置页是同一个函数 `kb_import::export::run`；进度打在 stderr。

use std::{path::{Path, PathBuf}, sync::Arc};

use kb_command::Engine;
use kb_domain::Store;
use kb_import::{
    export::{self, Event, Job},
    Cancel,
};

const USAGE: &str = "用法：kb <知识库文件夹> export <目标文件夹> [--notes] [--boards]";

pub fn run(vault: &Path, store: Arc<dyn Store>, engine: &Engine, args: &[String]) -> Result<(), String> {
    let (mut out, mut notes, mut boards) = (None, false, false);
    for a in args {
        match a.as_str() {
            "--notes" => notes = true,
            "--boards" => boards = true,
            s if out.is_none() && !s.starts_with("--") => out = Some(PathBuf::from(s)),
            _ => return Err(USAGE.into()),
        }
    }
    let out = out.ok_or(USAGE)?;
    let both = !notes && !boards;
    let job = Job {
        store,
        vault: vault.to_path_buf(),
        out,
        notes: notes || both,
        boards: boards || both,
        geometry: engine.settings().space.geometry(),
        settings: export::Settings::load(Some(vault))?,
    };
    let report = export::run(&job, &Cancel::default(), &mut |e| {
        if let Event::Progress { done, total } = e {
            eprintln!("导出 {done} / {total}");
        }
    })?;
    for m in &report.missing {
        eprintln!("库里没有附件：{m}");
    }
    println!("导出笔记 {}、附件 {}、白板 {} → {}", report.notes, report.files, report.boards, report.dir.display());
    Ok(())
}
