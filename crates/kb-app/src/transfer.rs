//! 导入、导出两件后台活在界面上的样子（design/inbox.md 第 5 节、design/export.md、ui-redesign.md「导入导出规矩」）。
//! 后台线程（kb-import 的 `spawn`，ops.rs 起）各自报自己的事件；这里把它们折成界面只认的一种 `Phase`：
//! 闲着 / 跑着（n / 总数）/ 导出做完（要打开的文件夹）/ 出错（一句原因）。收集盒的进度行和设置页的导出一节只读它。
//! 导入做完不留状态（卡已经落在页上，进度行收掉）；取消同样回到闲着。

use std::path::{Path, PathBuf};

use kb_import::{export, Event};

/// 哪一件活。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Import,
    Export,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Phase {
    #[default]
    Idle,
    Running { done: usize, total: usize },
    /// 导出做完了，文件夹在这（"打开文件夹"开它）。
    Exported(PathBuf),
    Failed(String),
}

impl Phase {
    /// 进度条走了多少，0–1（总数是 0 时算走完：空库导出一瞬间就完）。
    pub fn fraction(&self) -> f32 {
        match self {
            Phase::Running { done, total } if *total > 0 => (*done as f32 / *total as f32).clamp(0.0, 1.0),
            Phase::Running { .. } => 1.0,
            _ => 0.0,
        }
    }

    pub fn running(&self) -> bool {
        matches!(self, Phase::Running { .. })
    }
}

/// 导入线程的事件 → 界面状态；做完时带上所有批次的操作 id（命令线程记成一次撤销）。
pub fn import_phase(e: Event) -> (Phase, Vec<String>) {
    match e {
        Event::Progress { done, total } => (Phase::Running { done, total }, Vec::new()),
        Event::Finished(Ok(r)) => (r.failed.map_or(Phase::Idle, Phase::Failed), r.ops),
        Event::Finished(Err(e)) => (Phase::Failed(e), Vec::new()),
    }
}

/// 导出线程的事件 → 界面状态；中途取消回到闲着（写了一半的文件夹留在库外，用户自己删）。
pub fn export_phase(e: export::Event) -> Phase {
    match e {
        export::Event::Progress { done, total } => Phase::Running { done, total },
        export::Event::Finished(Ok(r)) if r.cancelled => Phase::Idle,
        export::Event::Finished(Ok(r)) => Phase::Exported(r.dir),
        export::Event::Finished(Err(e)) => Phase::Failed(e),
    }
}

/// 在资源管理器里打开文件夹（不等它，开不了就写日志：界面没有错误位置）。
pub fn open_folder(dir: &Path) {
    if let Err(e) = std::process::Command::new("explorer").arg(dir).spawn() {
        eprintln!("打不开文件夹 {}：{e}", dir.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_export_is_idle_and_finished_export_keeps_dir() {
        let done = |cancelled| export::Event::Finished(Ok(export::Report { dir: "x".into(), cancelled, ..Default::default() }));
        assert_eq!(export_phase(done(true)), Phase::Idle);
        assert_eq!(export_phase(done(false)), Phase::Exported("x".into()));
    }

    #[test]
    fn import_failure_keeps_the_batches_already_written() {
        let r = kb_import::Report { ops: vec!["a".into()], failed: Some("坏了".into()), ..Default::default() };
        assert_eq!(import_phase(Event::Finished(Ok(r))), (Phase::Failed("坏了".into()), vec!["a".to_string()]));
    }
}
