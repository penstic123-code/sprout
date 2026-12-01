//! 表格格子上的编辑：egui 单行输入框盖在那一格上，字号颜色跟着格子里的字（照 note_edit.rs 的做法）。
//! 只管"画输入框、改缓冲区、说写完没有"；保存（`update_sheet` 的 `set`）由调用方做。格子的位置取组件上一帧报的落点，
//! 所以白板和页面共用这一份：谁画的组件，谁把那一帧的落点递进来。回车、Tab、点到别处、Esc 都是写完（Esc 的意思见 egui_layer::esc）。

use egui::{Id, TextEdit};
use kb_domain::{sheet::Sheet, Id as Uid, Snapshot};
use kb_scene::components::Hit;
use kb_theme::Theme;
use serde_json::json;

use crate::{edit::Outcome, egui_layer::{bare, ending, field, focus_once, Ending}, ops::Request};

pub struct SheetEdit {
    pub comp: Uid,
    pub row: String,
    pub col: String,
    /// 开始时格子里的原文（没变就不存）。
    start: String,
    pub text: String,
    /// 刚进入编辑：第一帧把光标放进去。
    fresh: bool,
}

impl SheetEdit {
    /// 表格不在快照里（刚被删）就是 None。
    pub fn open(snap: &Snapshot, comp: Uid, row: String, col: String) -> Option<Self> {
        let s: Sheet = serde_json::from_str(&snap.components.get(&comp)?.data).ok()?;
        let start = s.cell(&row, &col).to_string();
        Some(Self { comp, row, col, text: start.clone(), start, fresh: true })
    }

    /// 要发的 `update_sheet`；没改就是 None。
    pub fn save(&self) -> Option<Request> {
        (self.text != self.start).then(|| Request::Act("update_sheet", json!({ "component": self.comp, "set": [{ "row": self.row, "col": self.col, "value": self.text }] })))
    }

    fn hit(&self) -> Hit {
        Hit::Cell(self.comp, self.row.clone(), self.col.clone())
    }
}

/// 加一行 / 一列：点边上的"＋"。
pub fn grow(comp: Uid, col: bool) -> Request {
    let edit = if col { json!({ "add_cols": [{ "label": "新列" }] }) } else { json!({ "add_rows": [{}] }) };
    let mut args = edit;
    args["component"] = json!(comp);
    Request::Act("update_sheet", args)
}

/// pills 是组件上一帧报的落点（屏幕物理像素）；格子不在其中（滚出视野、被删）就不显示，缓冲区留着。
pub fn show(ctx: &egui::Context, e: &mut SheetEdit, pills: &[(kb_scene::draw::Rect, Hit)], theme: &Theme, dpr: f32) -> Outcome {
    let want = e.hit();
    let Some(r) = pills.iter().find_map(|(r, h)| (*h == want).then_some(*r)) else { return Outcome::Keep };
    let st = theme.component_style(kb_domain::view::KIND, "table");
    let k = (r[3] - r[1]) / st.band;
    let r = r.map(|v| v / dpr);
    let w = (r[2] - r[0]).max(1.0);
    // 输入框铺表格的纸色：盖住格子里原来画的字（新列的"新列"之类），打字时下面不透出旧字。
    let paper = crate::egui_layer::color32(st.fill.0);
    let resp = field(ctx, "sheet-cell-area", [r[0], r[1]], st.body.color.0, st.body.size * k / dpr, st.body.weight, |ui| {
        ui.add_sized([w, (r[3] - r[1]).max(1.0)], bare(TextEdit::singleline(&mut e.text)).background_color(paper).id(Id::unique("sheet-cell")))
    });
    focus_once(&resp, &mut e.fresh);
    match ending(ctx, &resp) {
        Ending::Keep => Outcome::Keep,
        Ending::Commit => Outcome::Done,
        Ending::Cancel => {
            e.text = e.start.clone();
            Outcome::Done
        }
    }
}
