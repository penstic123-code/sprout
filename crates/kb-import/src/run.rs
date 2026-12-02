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

use kb_domain::{Id, Status, Store};
use serde_json::{json, Value};

use crate::{
    pipeline::{Pipeline, Shared},
    provenance::{Batch, Provenance},
    tree::Tree,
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

/// 一个读不了、放不进的文件：路径（重试就是再导它）和一句原因。
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub path: std::path::PathBuf,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// 新建的卡（含主题卡）。
    pub created: usize,
    /// 新建的内容卡（笔记、对话、附件；不含主题卡）。
    pub added: usize,
    /// 已在库里、跳过的。
    pub skipped: usize,
    /// 读不了、放不进的文件，各带一句原因（失败项点开看、重试）。
    pub failures: Vec<Failure>,
    /// 这次涉及到的内容卡：新建的，和库里已有而跳过的（"查看"按它们找位置）。
    pub cards: Vec<Id>,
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
    let batch = Batch::now();
    let mut report = Report::default();
    let mut pipes = Vec::new();
    for source in &job.sources {
        match Tree::read(source) {
            Ok(tree) => pipes.push(Pipeline::new(tree, Provenance::picked(&batch, source), job.status, &snap, &mut shared, &*job.store, None)?),
            Err(e) => {
                report.failures.push(Failure { path: source.clone(), why: e });
            }
        }
    }
    // 点名要导的就这一个文件却认不出：直接说（文件夹里的、几个里的一个认不出只是跳过）。
    if let ([source], [only]) = (&job.sources[..], &pipes[..])
        && source.is_file()
        && only.unrecognized()
        && only.units().is_empty()
    {
        return Err(format!("认不出 {}：不是 ChatGPT 或 Claude 的对话导出", source.display()));
    }
    write(&mut pipes, job.settings.chunk.max(1), submit, cancel, on, &mut report);
    report.failures.extend(pipes.iter().flat_map(Pipeline::failures));
    report.failures.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(report)
}

/// 一批批交出去，直到做完、取消或有一批没写成。
fn write(pipes: &mut [Pipeline], chunk: usize, submit: &mut dyn Submit, cancel: &Cancel, on: &mut dyn FnMut(Event), report: &mut Report) {
    let total: usize = pipes.iter().map(|p| p.units().len()).sum();
    let mut done = 0;
    on(Event::Progress { done, total });
    for p in pipes {
        let units = p.units().to_vec();
        for group in units.chunks(chunk) {
            if cancel.is_set() {
                report.cancelled = true;
                return;
            }
            let mut steps: Vec<Value> = Vec::new();
            // 批交成功才算数。
            let (mut made, mut added, mut skipped, mut cards) = (0, 0, 0, Vec::new());
            for &u in group {
                let s = p.steps(u);
                let at = p.target(u);
                if at.twin {
                    skipped += 1;
                    cards.push(at.id);
                } else if !s.is_empty() {
                    added += 1;
                    cards.push(at.id);
                }
                // 新建的卡连这一批里新建的主题卡。
                made += s.iter().filter(|x| x["name"] == "create").count();
                steps.extend(s);
            }
            if !steps.is_empty() {
                match submit.batch(json!({ "commands": steps }), None) {
                    Ok(out) => report.ops.extend(out["op"].as_str().map(str::to_string)),
                    Err(e) => {
                        report.failed = Some(e);
                        return;
                    }
                }
            }
            report.created += made;
            report.added += added;
            report.skipped += skipped;
            report.cards.append(&mut cards);
            done += group.len();
            on(Event::Progress { done, total });
        }
    }
}

/// 拖到白板上的一篇笔记过了导入管线：它的卡（库里已有的或这次要建的），和先要交的几步。
pub struct Brought {
    pub id: Id,
    pub steps: Vec<Value>,
}

/// 把几个 Markdown / 文本文件过一遍和批量导入同一套内容处理，但不写库：调用方把返回的步骤和"摆到白板上"拼进同一个 batch。
/// 和 `files` 一一对应；None = 这一个读不了。在调用方的线程上做（只有几个文字文件）。
pub fn bring(store: &dyn Store, files: &[PathBuf]) -> Vec<Option<Brought>> {
    let snap = store.snapshot();
    let mut shared = Shared::new(&snap);
    let batch = Batch::now();
    files
        .iter()
        .map(|file| {
            let tree = Tree::read(file).inspect_err(|e| eprintln!("{e}")).ok()?;
            let mut p = Pipeline::new(tree, Provenance::picked(&batch, file), Status::Confirmed, &snap, &mut shared, store, None).inspect_err(|e| eprintln!("{e}")).ok()?;
            let unit = *p.units().first()?;
            let steps = p.steps(unit);
            let at = p.target(unit);
            (at.twin || !steps.is_empty()).then_some(Brought { id: at.id, steps })
        })
        .collect()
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
