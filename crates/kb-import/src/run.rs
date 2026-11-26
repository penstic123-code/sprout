//! 一次导入（design/inbox.md 5.7）：先数出总数，再每 `chunk` 个单元拼成一个 batch 交出去；每批之后报一次进度、看一眼取消标志。
//! 取消停在当前批之后，已建的卡留下（一批是一次写入，所以库里永远是整批）；所有批次的操作 id 交回调用方，记成一次撤销。

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
};

use kb_domain::{Status, Store};
use serde_json::{json, Value};

use crate::{
    pipeline::{Pipeline, Shared},
    Settings, Submit,
};

/// 一次导入要做什么。
pub struct Job {
    pub store: Arc<dyn Store>,
    /// 文件或文件夹，可以几个。
    pub sources: Vec<PathBuf>,
    /// 库外批量导入是 confirmed（用户已有的东西，不让每日整理逐张过）；投递口是 draft。
    pub status: Status,
    pub settings: Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// 做完了 done 个单元（一张卡，主题卡跟着它的成员），一共 total 个。开始时报一次 0。
    Progress { done: usize, total: usize },
    /// `spawn` 起的线程跑完了（`run` 直接返回结果，不发这个）。
    Finished(Result<Report, String>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// 新建的卡（含主题卡）。
    pub created: usize,
    /// 已在库里、跳过的。
    pub skipped: usize,
    /// 每批的操作 id，从先到后：调用方记成一次撤销动作（和整理的 `Request::Organized` 同一种）。
    pub ops: Vec<String>,
    pub cancelled: bool,
    /// 一批没写成（参数被命令层拒了、存储出错）：停在这里，之前的批次留着、`ops` 里有它们。
    pub failed: Option<String>,
}

/// 取消标志：置上后停在当前批之后。
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// 在调用方的线程上跑完一次导入（命令行 `kb import` 用；界面经 `spawn`）。
pub fn run(job: &Job, submit: &mut dyn Submit, cancel: &Cancel, on: &mut dyn FnMut(Event)) -> Result<Report, String> {
    let snap = job.store.snapshot();
    let mut shared = Shared::new(&snap);
    let mut pipes = job.sources.iter().map(|s| Pipeline::new(s, job.status, &snap, &mut shared, &*job.store, None)).collect::<Result<Vec<_>, _>>()?;
    let total: usize = pipes.iter().map(|p| p.units().len()).sum();
    let chunk = job.settings.chunk.max(1);
    let mut report = Report::default();
    let mut done = 0;
    on(Event::Progress { done, total });
    for p in &mut pipes {
        let units = p.units().to_vec();
        for group in units.chunks(chunk) {
            if cancel.is_set() {
                report.cancelled = true;
                return Ok(report);
            }
            let mut steps: Vec<Value> = Vec::new();
            let mut made = 0;
            for &u in group {
                let s = p.steps(u, &*job.store);
                if s.is_empty() {
                    report.skipped += 1;
                }
                // 只数真正新建的卡（含这一批里新建的主题卡）；只补连线的不算。批交成功才加到报告里。
                made += s.iter().filter(|x| x["name"] == "create").count();
                steps.extend(s);
            }
            if !steps.is_empty() {
                match submit.batch(json!({ "commands": steps }), None) {
                    Ok(out) => {
                        report.created += made;
                        report.ops.extend(out["op"].as_str().map(str::to_string));
                    }
                    Err(e) => {
                        report.failed = Some(e);
                        return Ok(report);
                    }
                }
            }
            done += group.len();
            on(Event::Progress { done, total });
        }
    }
    Ok(report)
}

/// 正在跑的导入或导出：`cancel` 停在当前批（导出是当前单元）之后；drop 不等它，`join` 才等。
pub struct Handle {
    pub(crate) cancel: Cancel,
    pub(crate) thread: JoinHandle<()>,
}

impl Handle {
    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    pub fn join(self) {
        let _ = self.thread.join();
    }
}

/// 起一条 kb-import 线程跑 `job`：进度和最后的 `Event::Finished` 都经 `on` 交出（界面在里面转发并叫醒窗口）。
pub fn spawn(job: Job, mut submit: impl Submit + Send + 'static, mut on: impl FnMut(Event) + Send + 'static) -> Handle {
    let cancel = Cancel::default();
    let flag = cancel.clone();
    let thread = thread::Builder::new()
        .name("kb-import".into())
        .spawn(move || {
            let out = run(&job, &mut submit, &flag, &mut on);
            on(Event::Finished(out));
        })
        .expect("起不了导入线程");
    Handle { cancel, thread }
}
