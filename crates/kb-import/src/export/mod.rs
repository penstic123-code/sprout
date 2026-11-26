//! 导出（design/export.md）：知识库 → 库外一个干净的文件夹：`notes/` 的 Markdown、`files/` 的附件、`boards/` 每块白板一份 JSON Canvas。
//! 只读快照和 `files/`，从不往知识库里写；不产生 `Change`、不进操作日志，所以不经命令层。
//! 形状和导入一样：`run` 在调用方线程上跑（命令行），`spawn` 起一条 kb-export 线程（设置页），进度、取消、结果同一套。

mod canvas;
mod layout;
mod names;
mod notes;
mod settings;

use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use kb_domain::{Id, Store};
use kb_layout::space::{Geometry, Spaces};

pub use settings::Settings;

use crate::{Cancel, Handle};

/// 一次导出要做什么。
pub struct Job {
    pub store: Arc<dyn Store>,
    /// 知识库文件夹（附件从它的 files/ 复制）。
    pub vault: PathBuf,
    /// 目标文件夹：不存在或是空的，不能在知识库里。
    pub out: PathBuf,
    /// 导全部笔记（Markdown + 附件）。
    pub notes: bool,
    /// 导每块白板（JSON Canvas）；白板上摆着的卡的笔记总跟着导，不然画布里的卡指向不存在的文件。
    pub boards: bool,
    /// 框的几何：调用方从命令设置 `[space]` 取（kb-command `SpaceSettings::geometry`）。
    pub geometry: Geometry,
    pub settings: Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// 做完了 done 个单元（一篇笔记或一块白板），一共 total 个。开始报一次 0，之后每 `[export] chunk` 个报一次，最后一个必报。
    Progress { done: usize, total: usize },
    /// `spawn` 起的线程跑完了（`run` 直接返回结果，不发这个）。
    Finished(Result<Report, String>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// 导到的文件夹（界面"打开文件夹"开它）。
    pub dir: PathBuf,
    pub notes: usize,
    pub files: usize,
    pub boards: usize,
    /// 正文里引用了、库里却没有的附件。
    pub missing: Vec<String>,
    /// 中途取消：已写的文件留在目标文件夹里（在库外）。
    pub cancelled: bool,
}

/// 在调用方的线程上跑完一次导出（命令行 `kb export` 用；界面经 `spawn`）。
pub fn run(job: &Job, cancel: &Cancel, on: &mut dyn FnMut(Event)) -> Result<Report, String> {
    prepare(&job.vault, &job.out)?;
    let snap = job.store.snapshot();
    let names = names::Names::new(&snap, job.store.file_stems().map_err(|e| e.to_string())?);
    let boards: Vec<_> = if job.boards {
        let mut r: Vec<_> = snap.regions.values().collect();
        r.sort_by_key(|r| r.id);
        r
    } else {
        Vec::new()
    };
    let shown: HashSet<Id> = boards.iter().flat_map(|b| snap.instances.iter().filter(move |i| i.region == b.id).map(|i| i.node)).collect();
    // 按 id 排：每次导出顺序一样。
    let picked: BTreeMap<Id, _> = snap.nodes.values().filter(|n| names.file(n.id).is_some() && (job.notes || shown.contains(&n.id))).map(|n| (n.id, n)).collect();

    let total = picked.len() + boards.len();
    let chunk = job.settings.chunk.max(1);
    let mut report = Report { dir: job.out.clone(), ..Report::default() };
    let mut done = 0;
    on(Event::Progress { done, total });
    let mut tick = |on: &mut dyn FnMut(Event)| {
        done += 1;
        if done % chunk == 0 || done == total {
            on(Event::Progress { done, total });
        }
    };

    let notes_dir = job.out.join(kb_domain::note::NOTES_DIR);
    let mut files = notes::Files::new(&job.vault, &job.out);
    if !picked.is_empty() {
        fs::create_dir_all(&notes_dir).map_err(|e| format!("建不了 {}：{e}", notes_dir.display()))?;
    }
    for (id, node) in picked {
        if cancel.is_set() {
            report.cancelled = true;
            break;
        }
        let name = names.file(id).expect("挑出来的都有文件名");
        let text = notes::render(node, snap.props.get(&id), &names);
        fs::write(notes_dir.join(format!("{name}.md")), text).map_err(|e| format!("写不了 {name}.md：{e}"))?;
        files.copy(&node.body)?;
        report.notes += 1;
        tick(on);
    }
    (report.files, report.missing) = (files.copied, files.missing);

    let boards_dir = job.out.join(BOARDS_DIR);
    if !boards.is_empty() && !report.cancelled {
        fs::create_dir_all(&boards_dir).map_err(|e| format!("建不了 {}：{e}", boards_dir.display()))?;
        let spaces = Spaces::of(&snap, job.geometry);
        let mut taken = HashSet::new();
        for b in boards {
            if cancel.is_set() {
                report.cancelled = true;
                break;
            }
            let name = names::claim(&mut taken, &kb_domain::note::file_stem(&b.name));
            let doc = canvas::board(&snap, b, &spaces, job.geometry, &names, &job.settings);
            let text = serde_json::to_string_pretty(&doc).expect("JSON 必能写出");
            fs::write(boards_dir.join(format!("{name}.canvas")), text).map_err(|e| format!("写不了 {name}.canvas：{e}"))?;
            report.boards += 1;
            tick(on);
        }
    }
    Ok(report)
}

/// 起一条 kb-export 线程跑 `job`：进度和最后的 `Event::Finished` 都经 `on` 交出（界面在里面转发并叫醒窗口）。
pub fn spawn(job: Job, mut on: impl FnMut(Event) + Send + 'static) -> Handle {
    let cancel = Cancel::default();
    let flag = cancel.clone();
    let thread = thread::Builder::new()
        .name("kb-export".into())
        .spawn(move || {
            let out = run(&job, &flag, &mut on);
            on(Event::Finished(out));
        })
        .expect("起不了导出线程");
    Handle { cancel, thread }
}

/// 白板文件夹（JSON Canvas 文件）。
const BOARDS_DIR: &str = "boards";

/// 目标文件夹：在知识库里（或就是知识库）就拒绝，已有东西也拒绝；都没问题就建好。
/// 先找到它最近的已存在的上级再比：还没建就比，免得 `create_dir_all` 先在库里建出空文件夹。
fn prepare(vault: &Path, out: &Path) -> Result<(), String> {
    let vault = fs::canonicalize(vault).map_err(|e| format!("找不到知识库 {}：{e}", vault.display()))?;
    let abs = std::path::absolute(out).map_err(|e| format!("目标文件夹不对：{e}"))?;
    let base = abs.ancestors().find(|p| p.exists()).ok_or("目标文件夹不对")?;
    let real = fs::canonicalize(base).map_err(|e| format!("目标文件夹不对：{e}"))?.join(abs.strip_prefix(base).expect("上级必是前缀"));
    if real.starts_with(&vault) {
        return Err("不能导出到知识库里面".into());
    }
    if base == abs && fs::read_dir(&abs).map_err(|e| format!("目标不是文件夹：{e}"))?.next().is_some() {
        return Err(format!("目标文件夹不是空的：{}", out.display()));
    }
    fs::create_dir_all(&abs).map_err(|e| format!("建不了 {}：{e}", out.display()))
}
