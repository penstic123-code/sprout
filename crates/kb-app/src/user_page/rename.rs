//! 页名就地改名（非主页、非固定页）：点顶行的页名，名字变成一行输入框（egui 只打字，字和线由 kb-ui 铺在下面，同搜索框的做法）。
//! 回车写（update_page { name }）、Esc 放弃；空名、没改都不发。主页顶行是日期、固定页是系统页，都不改名。

use egui::{Color32, Id, Key, TextEdit};
use kb_domain::Id as PageId;
use kb_scene::draw::Rect;
use kb_theme::Theme;
use serde_json::json;

use crate::{egui_layer::{bare, line_field}, ops::Request};

pub struct Rename {
    page: PageId,
    was: String,
    pub text: String,
    /// 刚进入编辑：第一帧把光标放进去。
    fresh: bool,
}

impl Rename {
    pub fn new(page: PageId, name: &str) -> Self {
        Self { page, was: name.into(), text: name.into(), fresh: true }
    }

    /// 要发的请求；空名、没改就是 None。
    pub fn commit(&self) -> Option<Request> {
        let name = self.text.trim();
        (!name.is_empty() && name != self.was).then(|| Request::Page(json!({ "page": self.page, "name": name })))
    }
}

/// egui 那一趟：字打在 rect（物理像素）里，字色透明（kb-ui 已按同一份字画好，这里只出光标和选区）。
/// 回车 = Some(true)，Esc = Some(false)，还在改 = None。
pub fn show(ctx: &egui::Context, r: &mut Rename, rect: Rect, theme: &Theme, dpr: f32) -> Option<bool> {
    let resp = line_field(ctx, "page-rename-area", rect, theme, dpr, "user_page", |ui, size| {
        ui.visuals_mut().override_text_color = Some(Color32::TRANSPARENT);
        ui.add_sized(size, bare(TextEdit::singleline(&mut r.text)).id(Id::unique("page-rename")))
    });
    if std::mem::take(&mut r.fresh) {
        resp.request_focus();
    }
    ctx.input(|i| {
        if i.key_pressed(Key::Escape) {
            Some(false)
        } else {
            (resp.lost_focus() && i.key_pressed(Key::Enter)).then_some(true)
        }
    })
}
