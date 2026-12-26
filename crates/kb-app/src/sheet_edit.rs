//! 表格格子上的编辑：egui 单行输入框盖在那一格上，字号颜色跟着格子里的字（照 note_edit.rs 的做法）。
//! 只管"画输入框、改缓冲区、说写完没有"；保存（`update_sheet` 的 `set`）由调用方做。格子的位置取组件上一帧报的落点，
//! 所以白板和页面共用这一份：谁画的组件，谁把那一帧的落点递进来。回车、Tab、Esc 是写完（egui_layer::ending），按到格子外面由白板收口（edit_press.rs）。

use kb_domain::{sheet::Sheet, Id as Uid, Snapshot};
use kb_scene::components::Hit;
use kb_theme::Theme;
use serde_json::json;

use crate::{egui_layer::{field, Ending, LineEdit}, ops::Request};

pub struct SheetEdit {
    pub comp: Uid,
    pub row: String,
    pub col: String,
    /// 缓冲区；原文（`line.was`）是开始时格子里的字（没变就不存）。
    pub line: LineEdit,
}

impl SheetEdit {
    /// 表格不在快照里（刚被删）就是 None。
    pub fn open(snap: &Snapshot, comp: Uid, row: String, col: String) -> Option<Self> {
        let s: Sheet = serde_json::from_str(&snap.components.get(&comp)?.data).ok()?;
        let start = s.cell(&row, &col).to_string();
        Some(Self { comp, row, col, line: LineEdit::new(start) })
    }

    /// 要发的 `update_sheet`；没改就是 None。
    pub fn save(&self) -> Option<Request> {
        (self.line.text != self.line.was).then(|| Request::act("update_sheet", json!({ "component": self.comp, "set": [{ "row": self.row, "col": self.col, "value": self.line.text }] })))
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
    Request::act("update_sheet", args)
}

/// pills 是组件上一帧报的落点（屏幕物理像素）；格子不在其中（滚出视野、被删）就不显示，缓冲区留着。at 同 note_edit.rs。
pub fn show(ctx: &egui::Context, e: &mut SheetEdit, pills: &[(kb_scene::draw::Rect, Hit)], theme: &Theme, dpr: f32, at: &mut Option<egui::Rect>) -> Ending {
    let want = e.hit();
    let Some(r) = pills.iter().find_map(|(r, h)| (*h == want).then_some(*r)) else { return Ending::Keep };
    let st = theme.component_style(kb_domain::view::KIND, "table");
    let k = (r[3] - r[1]) / st.band;
    let r = r.map(|v| v / dpr);
    let w = (r[2] - r[0]).max(1.0);
    // 输入框铺表格的纸色：盖住格子里原来画的字（新列的"新列"之类），打字时下面不透出旧字。
    let paper = crate::egui_layer::color32(st.fill.0);
    let resp = field(ctx, "sheet-cell-area", [r[0], r[1]], st.body.color.0, st.body.size * k / dpr, st.body.weight, |ui| {
        e.line.edit(ui, [w, (r[3] - r[1]).max(1.0)], "sheet-cell", |t| t.background_color(paper))
    });
    *at = Some(resp.rect);
    e.line.end(ctx, &resp)
}
