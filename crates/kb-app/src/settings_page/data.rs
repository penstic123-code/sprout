//! 设置页"数据"一节（design/data.md「备份和恢复」）：两行图标钮，备份（选一个文件夹，存一个 zip）和从备份恢复（选 zip，恢复成它旁边的新文件夹再换过去）。
//! 选框在自己的线程上（image_pick.rs 的 `Pick`），选完这里每帧收到、发请求；进展和结果走全局状态条，页上不留状态。

use std::path::PathBuf;

use kb_scene::draw::Rect;
use kb_ui::{Event, Flags, Icon, Ui};

use super::id;
use crate::{image_pick::Pick, ops::Request};

#[derive(Default)]
pub struct Data {
    backup: Pick<Option<PathBuf>>,
    restore: Pick<Option<PathBuf>>,
}

impl Data {
    /// 一行右边的图标钮（`name` 是 `Ctl::name`）。
    pub fn button(&self, ui: &mut Ui, r: Rect, name: &str, icon: Icon) {
        let b = ui.size("icon_button");
        let (x, y) = (r[2] - b[0], (r[1] + r[3] - b[1]) / 2.0);
        ui.icon_button(id(name), [x, y, x + b[0], y + b[1]], icon, Flags::default());
    }

    /// 点了哪个钮：开对应的选框。
    pub fn handle(&mut self, e: &Event) {
        match *e {
            Event::Clicked(i) if i == id("backup") => self.backup.start(|d| d.set_title("备份到").pick_folder()),
            Event::Clicked(i) if i == id("restore") => self.restore.start(|d| d.set_title("从备份恢复").add_filter("备份", &["zip"]).pick_file()),
            _ => {}
        }
    }

    /// 选框关了：选了就是一个请求（每帧调一次）。
    pub fn poll(&mut self) -> Vec<Request> {
        let backup = self.backup.take().flatten().map(Request::Backup);
        let restore = self.restore.take().flatten().map(Request::Restore);
        backup.into_iter().chain(restore).collect()
    }
}
