//! 设置页"导出"一节（design/export.md、ui-redesign.md「导入导出规矩」导出）：导什么（分段：全部 / 笔记 / 白板）、导到哪（选文件夹，rfd）、
//! 一行"导出"，同一处三态：钮 → 进度条 + n / 总数 + × → "已导出到 文件夹名"（绿点）+"打开文件夹"。出错时那一处写原因、钮还在。
//! 状态（选了什么、进度）在这里，画和点击也在这里；摆放走设置页的小节表，进度行用 progress_row.rs。后台线程在 ops.rs（`Request::Export`）。

use std::path::PathBuf;

use kb_scene::draw::{Prim, Rect};
use kb_ui::{Event, Flags, Ui};

use super::id;
use crate::overlays::PageIn;
use crate::{image_pick::Pick, ops::Request, progress_row, transfer::{Kind, Phase}};

/// 分段的三档：写进导出任务的 (笔记, 白板)。
const WHAT: [(&str, bool, bool); 3] = [("全部", true, true), ("笔记", true, false), ("白板", false, true)];

#[derive(Default)]
pub struct Export {
    /// 选了 `WHAT` 的第几档。
    what: usize,
    dir: Option<PathBuf>,
    /// 后台线程推来的进度和结果（board_page 的 reply 写进来）。
    pub phase: Phase,
    pick: Pick<Option<PathBuf>>,
}

impl Export {
    /// 截图用：直接装上选好的文件夹和进度（截图没有选文件夹框、没有后台线程）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn fill(&mut self, dir: PathBuf, phase: Phase) {
        (self.dir, self.phase) = (Some(dir), phase);
    }

    /// 选文件夹框关了：选了就记下（每帧调一次）。
    pub fn poll(&mut self) {
        if let Some(Some(dir)) = self.pick.take() {
            self.dir = Some(dir);
        }
    }

    /// 导什么：一个分段，靠右。
    pub fn what_row(&self, ui: &mut Ui, ctl: Rect, name: &str) {
        let labels: Vec<&str> = WHAT.iter().map(|(l, ..)| *l).collect();
        ui.segmented(id(name), ctl, &labels, self.what);
    }

    /// 导到哪：文件夹名（没选是"未选"）+ "选择"钮。
    pub fn dir_row(&self, ui: &mut Ui, p: &PageIn, r: Rect, ctl: Rect) {
        let gap = p.theme.ui_style("settings_row", &[]).padding * p.dpr;
        let bw = ui.size("button")[0];
        ui.button_as(id("export_dir"), [r[2] - bw, ctl[1], r[2], ctl[3]], None, "选择", "button", Flags::default());
        let shown = self.dir.as_ref().and_then(|d| d.file_name().or(Some(d.as_os_str()))).map_or("未选".to_string(), |n| n.to_string_lossy().into_owned());
        ui.label([ctl[0] - gap, r[1], r[2] - bw - gap, r[3]], &shown, "settings_value");
    }

    /// 三态那一处：靠右，按钮 / 进度行 / "已导出 · 刚才"加"打开文件夹"。
    pub fn run_row(&self, ui: &mut Ui, p: &PageIn, r: Rect) {
        let d = p.dpr;
        let cy = (r[1] + r[3]) / 2.0;
        match &self.phase {
            Phase::Running { .. } => progress_row::frame(ui, r, &progress_row::In { theme: p.theme, d, phase: &self.phase, verb: "导出", go: id("export_go"), stop: id("export_stop"), right: true }),
            Phase::Exported(dir) => {
                let (open, dot) = (p.theme.ui_style("export_open", &[]), p.theme.ui_style("export_dot", &[]));
                let [ow, oh] = open.size.map(|v| v * d);
                let b = [r[2] - ow, cy - oh / 2.0, r[2], cy + oh / 2.0];
                ui.button_as(id("export_open"), b, None, "打开文件夹", "export_open", Flags::default());
                let (side, gap) = (dot.size[0] * d, dot.padding * d);
                let dx = b[0] - gap - side;
                ui.prims([Prim::Fill { rect: [dx, cy - side / 2.0, dx + side, cy + side / 2.0], radius: side / 2.0, corner: 1.0, color: dot.fill.0 }]);
                // 写清导到了哪：文件夹名（点右边的钮打开它）。
                let name = dir.file_name().unwrap_or(dir.as_os_str()).to_string_lossy();
                ui.label([r[0], r[1], dx - gap, r[3]], &format!("已导出到 {name}"), "settings_value");
            }
            // 清点、确认、导入结果是导入那边的态，导出不会到。
            Phase::Idle | Phase::Failed(_) | Phase::Scanning | Phase::Confirm(_) | Phase::Imported(_) => {
                let [bw, bh] = ui.size("ink_button");
                let b = [r[2] - bw, cy - bh / 2.0, r[2], cy + bh / 2.0];
                if let Phase::Failed(why) = &self.phase {
                    ui.label([r[0], r[1], b[0] - p.theme.ui_style("settings_row", &[]).padding * d, r[3]], why, "settings_value");
                }
                ui.button_as(id("export_run"), b, None, "导出", "ink_button", Flags { selected: false, disabled: self.dir.is_none() });
            }
        }
    }

    /// 一个点击或分段选择 → 请求（导出任务）；其余只改本地状态。
    pub fn handle(&mut self, e: &Event) -> Option<Request> {
        match *e {
            Event::Picked(i, k) if i == id("export_what") => self.what = k.min(WHAT.len() - 1),
            Event::Clicked(i) if i == id("export_dir") => self.pick.start(|d| d.pick_folder()),
            Event::Clicked(i) if i == id("export_run") => {
                let (_, notes, boards) = WHAT[self.what];
                return self.dir.clone().map(|dir| Request::Export { dir, notes, boards });
            }
            // × ：跑着就停；出错的那句话就点掉。
            Event::Clicked(i) if i == id("export_stop") => {
                if self.phase.running() {
                    return Some(Request::Stop(Kind::Export));
                }
                self.phase = Phase::Idle;
            }
            Event::Clicked(i) if i == id("export_open") => {
                if let Phase::Exported(dir) = &self.phase {
                    crate::open_folder::open_folder(dir);
                }
            }
            _ => {}
        }
        None
    }
}
