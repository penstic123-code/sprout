//! 设置页"知识库"一节（design/library.md）：一行 —— 当前库的名字（悬停是路径）和一颗 ⋯。库上的事全在 ⋯ 的菜单里
//! （复用白板菜单 `PopMenu`）：打开文件夹、移动、备份、恢复、新建、打开别处的库、教程库，再是最近开过的库。
//! 换库 = `library::switch`（记下 + 请外壳关窗口，退出后自动重新启动）。状态（最近列表、选文件夹框、菜单）在这里，画和点击也在这里。

use std::path::{Path, PathBuf};

use kb_scene::draw::Rect;
use kb_ui::{Event, Flags, Icon, Ui};

use super::id;
use crate::{
    image_pick::Pick,
    library,
    measure::Measure,
    ops::{Reply, Request},
    overlays::PageIn,
    pop_menu::{PopMenu, Row, column},
};

const MORE: &str = "lib_more";
const BACKUP: &str = "lib_backup";
const RESTORE: &str = "lib_restore";

/// 菜单里的一件事。
#[derive(Clone, Copy)]
enum Act {
    Reveal,
    Move,
    Backup,
    Restore,
    New,
    Open,
    Tutorial,
    /// 最近的第几个库。
    Recent(usize),
}

/// 菜单从上到下的固定几项（最近的库接在后面）。
const MENU: [(Act, Icon, &str); 7] = [
    (Act::Reveal, Icon::Folder, "打开文件夹"),
    (Act::Move, Icon::FolderMove, "移动…"),
    (Act::Backup, Icon::Copy, "备份"),
    (Act::Restore, Icon::History, "从备份恢复…"),
    (Act::New, Icon::Plus, "新建库"),
    (Act::Open, Icon::ChevronRight, "打开其他库…"),
    (Act::Tutorial, Icon::Book, "教程库"),
];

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
    menu: Option<PopMenu<Act, ()>>,
    /// ⋯ 钮这一帧在哪（菜单从它那里展开）。
    more_at: Option<Rect>,
    /// 截图用：下一帧画完 ⋯ 就把菜单打开。
    #[cfg(feature = "shots")]
    shot_open: bool,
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
        // 教程库菜单里有固定一项，最近里不再重复。
        let tutorial = library::tutorial_folder(&library::home());
        self.recent = library::Libraries::load(&library::state_dir()).others(current).into_iter().filter(|d| *d != tutorial).collect();
    }

    pub fn forget(&mut self) {
        self.read = false;
        self.close_menu();
    }

    /// 收起菜单；返回原来有没有开着（Esc 顺序用）。
    pub fn close_menu(&mut self) -> bool {
        self.menu.as_mut().is_some_and(PopMenu::close)
    }

    /// 截图用：不去读本机记下的最近列表（那是用户自己的），换两个样子库；`open` = 画完 ⋯ 就把菜单打开。
    #[cfg(feature = "shots")]
    pub fn for_shot(&mut self, open: bool) {
        (self.read, self.shot_open) = (true, open);
        self.recent = ["D:/笔记/旧库", "D:/书/读书笔记"].map(PathBuf::from).to_vec();
    }

    /// 那一行：左边库名（悬停出路径），右边 ⋯；菜单开着就画在 ⋯ 下面。
    pub fn row(&mut self, ui: &mut Ui, p: &PageIn, r: Rect, ctl: Rect, m: &mut Measure) {
        let gap = p.theme.ui_style("settings_row", &[]).padding * p.dpr;
        let btn = ui.size("icon_button");
        let at = [r[2] - btn[0], ctl[1], r[2], ctl[1] + btn[1]];
        let name = [r[0], r[1], at[0] - gap, r[3]];
        ui.label(name, &p.root.map_or_else(String::new, folder_name), "settings_label");
        let path = p.root.map(|d| d.display().to_string()).unwrap_or_default();
        ui.hover_tag(id(MORE).part("path"), name, [(name[0] + name[2]) / 2.0, name[1]], &path, "toolbar_tag", m);
        ui.icon_button(id(MORE), at, Icon::More, Flags::default());
        ui.hover_tag(id(MORE).part("tag"), at, [(at[0] + at[2]) / 2.0, at[1] - gap / 2.0], "更多", "toolbar_tag", m);
        self.more_at = Some(at);
        #[cfg(feature = "shots")]
        if std::mem::take(&mut self.shot_open) {
            self.open_menu(at);
        }
        if let Some(menu) = &mut self.menu {
            menu.frame(ui, p.theme, p.dpr, p.area);
        }
    }

    /// 快照备份一行：右侧「立即备份」与「恢复…」两颗按钮并排。
    pub fn backup_row(&self, ui: &mut Ui, p: &PageIn, r: Rect, ctl: Rect) {
        let gap = p.theme.ui_style("settings_row", &[]).padding * p.dpr;
        let min_w = ui.size("button")[0];
        let h = ctl[3] - ctl[1];
        let rw = ui.labelled_width("button", "恢复…").max(min_w);
        let bw = ui.labelled_width("button", "立即备份").max(min_w);
        let restore_r = [r[2] - rw, ctl[1], r[2], ctl[1] + h];
        let backup_r = [restore_r[0] - gap - bw, ctl[1], restore_r[0] - gap, ctl[1] + h];
        ui.button_as(id(BACKUP), backup_r, Some(Icon::Copy), "立即备份", "button", Flags::default());
        ui.button_as(id(RESTORE), restore_r, Some(Icon::History), "恢复…", "button", Flags::default());
    }

    fn open_menu(&mut self, at: Rect) {
        let fixed = MENU.iter().map(|&(act, icon, label)| (act, icon, label.to_string()));
        let recent = self.recent.iter().enumerate().map(|(k, d)| (Act::Recent(k), Icon::ChevronRight, folder_name(d)));
        let rows = fixed.chain(recent).map(|(act, icon, label)| Row { act, icon: Some(icon), label, selected: false }).collect();
        self.menu.get_or_insert_with(|| PopMenu::new("lib_menu")).open(at, column(rows), None, ());
    }

    /// 点击：⋯ 展开菜单、一键备份/恢复按钮、以及菜单项动作。失败的话变成一个 `Push(Said)`，走全局状态条（同备份）。
    pub fn handle(&mut self, events: &[Event]) -> Option<Request> {
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id(MORE))) {
            self.more_at.into_iter().for_each(|at| self.open_menu(at));
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id(BACKUP))) {
            self.backup.start(|d| d.set_title("备份到").pick_folder());
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id(RESTORE))) {
            self.restore.start(|d| d.set_title("从备份恢复").add_filter("备份", &["zip"]).pick_file());
        }
        let (act, ()) = self.menu.as_mut()?.handle(events)?;
        let home = library::home();
        match act {
            Act::Reveal => self.current.iter().for_each(|c| crate::open_folder::open_folder(c)),
            Act::Move => self.to.start(|d| d.set_title("移动到").pick_folder()),
            Act::Backup => self.backup.start(|d| d.set_title("备份到").pick_folder()),
            Act::Restore => self.restore.start(|d| d.set_title("从备份恢复").add_filter("备份", &["zip"]).pick_file()),
            Act::Open => self.pick.start(|d| d.pick_folder()),
            Act::New => return said(library::create_own(&home).and_then(|folder| library::switch(&folder))),
            Act::Tutorial => return said(library::switch(&library::tutorial_folder(&home))),
            Act::Recent(k) => return self.recent.get(k).and_then(|d| said(library::switch(d))),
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
