//! 导入、导出的线程：清点、起、停、把进度排回自己的队列（`Jobs` 记着正在跑的那几个）。

use std::{path::PathBuf, sync::{Arc, atomic::{AtomicBool, Ordering}}};

use kb_command::Ctx;
use kb_domain::Actor;

use super::{Reply, Request, Worker};
use crate::transfer::{self, Kind, Phase};

#[derive(Default)]
pub(super) struct Jobs {
    pub(super) import: Option<kb_import::Handle>,
    pub(super) export: Option<kb_import::Handle>,
    /// 正在清点的那一次：置上就是不要结果了。
    pub(super) scan: Option<Arc<AtomicBool>>,
}

impl Jobs {
    pub(super) fn drop_scan(&mut self) {
        if let Some(stop) = self.scan.take() {
            stop.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn slot(&mut self, kind: Kind) -> &mut Option<kb_import::Handle> {
        match kind {
            Kind::Import => &mut self.import,
            Kind::Export => &mut self.export,
        }
    }
}

impl Worker {
    /// 清点来源（只读库外文件）：数完把"等确认"推给界面。
    pub(super) fn scan(&mut self, sources: Vec<PathBuf>) {
        if self.jobs.import.is_some() || sources.is_empty() {
            return;
        }
        self.jobs.drop_scan();
        let stop = Arc::new(AtomicBool::new(false));
        self.jobs.scan = Some(stop.clone());
        self.push(Kind::Import, Phase::Scanning);
        let back = self.back.clone();
        std::thread::spawn(move || {
            let stopped = || stop.load(Ordering::Relaxed);
            let counts = kb_import::scan(&sources, &stopped);
            if !stopped() {
                let phase = Phase::Confirm(Arc::new(transfer::Asked { sources, counts }));
                let _ = back.send(Request::Transfer { kind: Kind::Import, phase, ops: Vec::new() });
            }
        });
    }

    /// 起一次导入：库外的东西是用户已有的，直接 confirmed（不让每日整理逐张过）。批次在导入线程上由命令层执行，
    /// 命令层的写入仍只有一个写入线程；起不来（设置读不了）或已经在导入就把原因推回界面。
    pub(super) fn import(&mut self, sources: Vec<PathBuf>) {
        if self.jobs.import.is_some() || sources.is_empty() {
            return;
        }
        let settings = match kb_import::Settings::load(Some(&self.vault)) {
            Ok(s) => s,
            Err(e) => return self.push(Kind::Import, Phase::Failed(e)),
        };
        let job = kb_import::Job { store: self.engine.shared_store(), sources, status: kb_domain::Status::Confirmed, settings };
        let engine = self.engine.clone();
        let submit = move |args, op| engine.exec("batch", args, &Ctx { op, ..Ctx::new(Actor::User) }).map_err(|e| e.to_string());
        let back = self.back.clone();
        self.jobs.import = Some(kb_import::spawn(job, submit, move |e| {
            let (phase, ops) = transfer::import_phase(e);
            let _ = back.send(Request::Transfer { kind: Kind::Import, phase, ops });
        }));
    }

    /// 起一次导出（只读，界面选好的文件夹不合格时 `export::run` 一开始就报错，原因原样推回界面）。
    pub(super) fn export(&mut self, dir: PathBuf, notes: bool, boards: bool) {
        if self.jobs.export.is_some() {
            return;
        }
        let settings = match kb_import::export::Settings::load(Some(&self.vault)) {
            Ok(s) => s,
            Err(e) => return self.push(Kind::Export, Phase::Failed(e)),
        };
        let job = kb_import::export::Job { store: self.engine.shared_store(), vault: self.vault.clone(), out: dir, notes, boards, geometry: self.engine.settings().space.geometry(), settings };
        let back = self.back.clone();
        self.jobs.export = Some(kb_import::export::spawn(job, move |e| {
            let _ = back.send(Request::Transfer { kind: Kind::Export, phase: transfer::export_phase(e), ops: Vec::new() });
        }));
    }

    /// 没起成的活：把原因当作它的结果排回自己的队列，界面走同一条路收。
    pub(super) fn push(&self, kind: Kind, phase: Phase) {
        let _ = self.back.send(Request::Transfer { kind, phase, ops: Vec::new() });
    }

    /// 关窗口：让正在跑的导入、导出在当前一步停下并等它们（写了一半的批次不被硬杀）。
    pub(super) fn stop_transfers(&mut self) {
        for h in [self.jobs.import.take(), self.jobs.export.take()].into_iter().flatten() {
            h.cancel();
            h.join();
        }
    }


    /// 停一次导入或导出（`Request::Stop`）。
    pub(super) fn stop(&mut self, kind: Kind) {
        if kind == Kind::Import {
            self.jobs.drop_scan();
        }
        self.jobs.slot(kind).iter().for_each(kb_import::Handle::cancel)
    }

    /// 导入、导出线程的进度到了（`Request::Transfer`）：跑完就放手，操作记成一次动作。
    pub(super) fn transferred(&mut self, kind: Kind, phase: Phase, ops: Vec<String>) -> Reply {
        if !phase.running() {
            // 线程发完最后一个事件就退出：这里放手，不等它。
            *self.jobs.slot(kind) = None;
        }
        self.record(ops);
        Reply::Transfer(kind, phase)
    }
}
