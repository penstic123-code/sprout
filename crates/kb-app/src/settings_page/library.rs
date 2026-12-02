//! 设置页"知识库"一节（design/library.md）：当前库的名字，新建自己的库、打开别处的库、回教程库，下面是最近开过的库。
//! 每行一个安静的图标钮；点了换库 = `library::switch`（记下 + 请外壳关窗口，退出后自动重新启动）。
//! 状态（最近列表、选文件夹框）在这里，画和点击也在这里；摆放走设置页的小节表。

use std::path::{Path, PathBuf};

use kb_scene::draw::Rect;
use kb_ui::{Event, Flags, Icon, Ui};

use super::id;
use crate::{image_pick::Pick, library, ops::{Reply, Request}, overlays::PageIn};

/// 固定的几行（最近的库是 `Ctl::LibRecent(k)`，名字取文件夹名）。
#[derive(Clone, Copy, PartialEq)]
pub enum Row {
    Current,
    /// 当前行右边的钮：在资源管理器 / 访达里打开这个库的文件夹（不占单独一行，所以不在小节表里）。
    Reveal,
    New,
    Open,
    /// 把当前库整个挪到别的文件夹里（design/library.md「移动知识库」）。
    Move,
    Tutorial,
    /// 备份整个库存成一个 zip，和从备份恢复成新库（design/data.md「备份和恢复」）：同一节，因为都是在管"库"。
    Backup,
    Restore,
}

impl Row {
    pub fn name(self) -> &'static str {
        match self {
            Row::Current => "lib_current",
            Row::New => "lib_new",
            Row::Open => "lib_open",
            Row::Move => "lib_move",
            Row::Reveal => "lib_reveal",
            Row::Tutorial => "lib_tutorial",
            Row::Backup => "lib_backup",
            Row::Restore => "lib_restore",
        }
    }
}

#[derive(Default)]
pub struct Library {
    /// 最近开过的、还在的、不是眼下这个的（开设置页时读一次）。
    recent: Vec<PathBuf>,
    /// 眼下开着的库（开设置页时记下；一个进程只开一个库，不会变）：显示、移动都对它。
    current: Option<PathBuf>,
    read: bool,
    pick: Pick<Option<PathBuf>>,
    /// 备份存到哪个文件夹、从哪个 zip 恢复的两个选框。
    backup: Pick<Option<PathBuf>>,
    restore: Pick<Option<PathBuf>>,
    /// 挪到哪个文件夹里的选框。
    to: Pick<Option<PathBuf>>,
}

fn folder_name(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}

impl Library {
    /// 设置页打开后的第一帧读最近列表（之后每帧不再读文件）；关页时 `forget`，下次打开重读。
    pub fn refresh(&mut self, current: Option<&Path>) {
        if std::mem::replace(&mut self.read, true) {
            return;
        }
        self.current = current.map(Path::to_path_buf);
        self.recent = library::Libraries::load(&library::state_dir()).others(current);
    }

    pub fn forget(&mut self) {
        self.read = false;
    }

    /// 最近的库有几个（小节表按它出行）。
    pub fn recent(&self) -> usize {
        self.recent.len()
    }

    /// 一行：当前库的名字，或右边一个图标钮；最近的行左边写库名。
    pub fn row(&self, ui: &mut Ui, p: &PageIn, which: Result<Row, usize>, r: Rect, ctl: Rect) {
        let gap = p.theme.ui_style("settings_row", &[]).padding * p.dpr;
        let bw = ui.size("button")[0];
        let button = |ui: &mut Ui, key: &str, icon: Icon, label: &str| ui.button_as(id(key), [r[2] - bw, ctl[1], r[2], ctl[3]], Some(icon), label, "button", Flags::default());
        match which {
            Ok(Row::Current) => {
                let name = p.root.map_or_else(String::new, folder_name);
                ui.label([ctl[0] - gap, r[1], r[2] - bw - gap, r[3]], &name, "settings_value");
                button(ui, Row::Reveal.name(), Icon::Folder, "显示");
            }
            Ok(Row::Reveal) => {}
            Ok(Row::Move) => button(ui, Row::Move.name(), Icon::FolderMove, "移动到…"),
            Ok(Row::New) => button(ui, Row::New.name(), Icon::Plus, "新建"),
            Ok(Row::Open) => button(ui, Row::Open.name(), Icon::ChevronRight, "选择"),
            Ok(Row::Tutorial) => button(ui, Row::Tutorial.name(), Icon::ChevronRight, "打开"),
            Ok(Row::Backup) => button(ui, Row::Backup.name(), Icon::Copy, "备份"),
            Ok(Row::Restore) => button(ui, Row::Restore.name(), Icon::History, "恢复"),
            Err(k) => {
                if let Some(path) = self.recent.get(k) {
                    ui.label([r[0], r[1], r[2] - bw - gap, r[3]], &folder_name(path), "settings_label");
                    button(ui, &format!("lib_recent:{k}"), Icon::ChevronRight, "打开");
                }
            }
        }
    }

    /// 点击：新建 / 选择 / 教程 / 最近的某个 → 换库；显示 / 移动 → 当前库的文件夹。
    /// 失败的话变成一个 `Push(Said)`，走全局状态条（同备份）。
    pub fn handle(&mut self, e: &Event) -> Option<Request> {
        let Event::Clicked(i) = *e else { return None };
        let home = library::home();
        if i == id(Row::New.name()) {
            return said(library::create_own(&home).and_then(|folder| library::switch(&folder)));
        } else if i == id(Row::Open.name()) {
            self.pick.start(|d| d.pick_folder());
        } else if i == id(Row::Reveal.name()) {
            self.current.iter().for_each(|c| crate::open_folder::open_folder(c));
        } else if i == id(Row::Move.name()) {
            self.to.start(|d| d.set_title("移动到").pick_folder());
        } else if i == id(Row::Tutorial.name()) {
            return said(library::switch(&library::tutorial_folder(&home)));
        } else if i == id(Row::Backup.name()) {
            self.backup.start(|d| d.set_title("备份到").pick_folder());
        } else if i == id(Row::Restore.name()) {
            self.restore.start(|d| d.set_title("从备份恢复").add_filter("备份", &["zip"]).pick_file());
        } else if let Some(path) = (0..self.recent.len()).find(|k| i == id(&format!("lib_recent:{k}"))).map(|k| self.recent[k].clone()) {
            return said(library::switch(&path));
        }
        None
    }

    /// 选框关了（每帧调一次，页关着也要收）：选了库文件夹就换过去；选了备份位置 / 备份文件就是一个请求。
    pub fn poll(&mut self) -> Vec<Request> {
        let switched = self.pick.take().flatten().and_then(|folder| said(library::switch(&folder)));
        let moved = self.to.take().flatten().zip(self.current.as_deref()).and_then(|(parent, cur)| said(library::request_move(cur, &parent)));
        let backup = self.backup.take().flatten().map(Request::Backup);
        let restore = self.restore.take().flatten().map(Request::Restore);
        switched.into_iter().chain(moved).chain(backup).chain(restore).collect()
    }
}

/// 换库失败的话 → 状态条请求；成功没有话说（窗口随后重启）。
fn said(r: Result<(), String>) -> Option<Request> {
    r.err().map(|msg| Request::Push(Reply::Said(msg)))
}
