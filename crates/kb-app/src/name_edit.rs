//! 区域名就地改名：双击名字签，egui 输入框盖在名字块上（衬一张签纸色挡住底下那份字），写完走 `Request::Retitle`（和卡片改标题同一条命令）。
//! 只管"画输入框、改缓冲区、说写完没有"；保存由 `Editing::into_requests` 做。

use egui::{Id, TextEdit};
use kb_domain::Id as Uid;
use kb_theme::Theme;

use crate::{edit::Outcome, egui_layer::{bare, color32, ending, field, focus_once, Ending}};

pub struct NameEdit {
    pub inst: Uid,
    pub node: Uid,
    pub was: String,
    pub text: String,
    fresh: bool,
}

impl NameEdit {
    pub fn new(inst: Uid, node: Uid, was: String) -> Self {
        Self { inst, node, text: was.clone(), was, fresh: true }
    }

    /// 要存的新名；没改、清空都不存（区域名不留空）。
    pub fn changed(&self) -> Option<String> {
        let now = self.text.trim();
        (!now.is_empty() && now != self.was).then(|| now.to_string())
    }
}

/// rect 是名字块（物理像素，hit.rs `name_rect`）；字号按块高除以行高反推，跟着缩放走。块不在这一帧画出来的区域里就不显示，缓冲区留着。
pub fn show(ctx: &egui::Context, e: &mut NameEdit, rect: Option<[f32; 4]>, theme: &Theme, dpr: f32) -> Outcome {
    let Some(rect) = rect else { return Outcome::Keep };
    let (l, t) = (&theme.frame.label, &theme.frame.tab);
    let r = rect.map(|v| v / dpr);
    let size = (r[3] - r[1]) / l.line_height.max(1.0);
    let back = color32(t.back.0);
    let resp = field(ctx, "frame-name-area", [r[0], r[1]], l.color.0, size, l.weight, |ui| {
        let w = (r[2] - r[0]).max(size * 6.0);
        ui.add_sized([w, r[3] - r[1]], bare(TextEdit::singleline(&mut e.text)).background_color(back).id(Id::unique("frame-name")))
    });
    // 刚打开时把现有名字整段选中：新白板直接打字就换掉默认名，改旧名也是常见的整个重写。
    if e.fresh {
        select_all(ctx, resp.id, &e.text);
    }
    focus_once(&resp, &mut e.fresh);
    match ending(ctx, &resp) {
        Ending::Keep => Outcome::Keep,
        Ending::Commit => Outcome::Done,
        Ending::Cancel => {
            e.text = e.was.clone();
            Outcome::Done
        }
    }
}

fn select_all(ctx: &egui::Context, id: Id, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut st = TextEdit::load_state(ctx, id).unwrap_or_default();
    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(text.chars().count()))));
    st.store(ctx, id);
}
