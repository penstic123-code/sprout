//! 卡片上的编辑：egui 输入框盖在标题和正文的位置上，跟着平移缩放走。
//! 只管"画输入框、改缓冲区、说编辑完没有"；保存（patch）由调用方做。

use egui::{Id, Key, TextEdit};
use kb_domain::{Id as Uid, Snapshot};
use kb_scene::{fit, ui::{EditBox, Slot}};
use kb_theme::Theme;

use crate::{
    egui_layer::{bare, esc_focused, focus_once, grab, untitled_hint, Ending},
    ops::Request,
};

pub struct Edit {
    pub inst: Uid,
    pub node: Uid,
    pub title: String,
    pub body: String,
    /// 开始编辑时的标题和正文：保存只发和它不同的字段，别人在这期间改的不会被旧值盖回去。
    pub start: (String, String),
    /// 自由文字（功能 text）：只编正文，标题保存时取正文第一行（canvas.rs save_card）。
    pub free: bool,
    /// 刚进入编辑：第一帧把光标放进标题（自由文字放进正文）。
    fresh: bool,
    /// 刚新建的卡（Created 回来时进的编辑）：结束时还是空的就删掉（canvas.rs save_card）。
    pub created: bool,
}

impl Edit {
    pub fn new(inst: Uid, node: Uid, title: String, body: String, free: bool) -> Self {
        Self { inst, node, start: (title.clone(), body.clone()), title, body, free, fresh: true, created: false }
    }

    /// 唯一的保存规则（普通收口、切页、退出窗口共用，避免两份规则分叉）：
    /// 只发真的变了的字段；正文只发改动那几行的 `Rewrite`（编辑期间 AI 改了同一张卡的别处，写回后两边都在，规则见 kb_domain::rewrite）；
    /// 标题并进正文那次撤销；自由文字标题取正文第一行（kb_domain::free_title），同步重算高度；新建空卡追加 `Discard`。
    pub fn into_requests(self, theme: &Theme, snap: &Snapshot) -> Vec<Request> {
        let mut out = Vec::new();
        let rewrite = kb_domain::rewrite::changed(&self.start.1, &self.body).map(|(range, old, new)| Request::Rewrite { node: self.node, range, old, new, join: false });
        let join = rewrite.is_some();
        out.extend(rewrite);
        if self.free {
            if join {
                let title = Some(kb_domain::free_title::of(&self.body)).filter(|t| !t.is_empty() && *t != self.start.0);
                let shown = title.as_deref().unwrap_or(&self.start.0);
                let resize = crate::canvas::size_of(theme, snap, self.inst)
                    .map(|(s, kind)| (self.inst, [s[0], fit::height(theme, &kind, shown, &self.body, s[0], None)]));
                out.push(Request::Patch { node: self.node, title, resize });
            }
        } else if self.title.trim() != self.start.0.trim() {
            out.push(Request::Retitle { node: self.node, title: self.title, join });
        }
        if self.created {
            out.push(Request::Discard(self.node));
        }
        out
    }
}

/// 正在编辑的东西：一张卡、一条线的批注，或表格的一个格子（同一时刻只有一个，点外面只结束它）。
pub enum Editing {
    Card(Edit),
    Note(crate::note_edit::NoteEdit),
    Sheet(crate::sheet_edit::SheetEdit),
    Name(crate::name_edit::NameEdit),
}

impl Editing {
    /// 正编辑的是不是 inst 这张卡：按在它身上（边、空隙）不收口编辑——收口会把还空着的新卡删掉，接着的拖动就落在一张没了的卡上。
    pub fn is_card(&self, inst: Uid) -> bool {
        matches!(self, Editing::Card(e) if e.inst == inst)
    }

    /// 唯一的保存收口（普通结束编辑、切页、退出窗口共用）；连线批注先核对快照里该线仍存活，绝不把刚删掉的线连回来。
    pub fn into_requests(self, theme: &Theme, snap: &Snapshot) -> Vec<Request> {
        match self {
            Editing::Card(e) => e.into_requests(theme, snap),
            Editing::Note(e) => {
                if !snap.relations.iter().any(|r| r.live() && e.key.is(r)) {
                    return Vec::new();
                }
                e.changed().into_iter().map(|note| Request::Connect { from: e.key.from, to: e.key.to, ty: Some(e.key.ty.clone()), note: Some(note), remove: false }).collect()
            }
            Editing::Sheet(e) => e.save().into_iter().collect(),
            Editing::Name(e) => e.changed().into_iter().map(|title| Request::Retitle { node: e.node, title, join: false }).collect(),
        }
    }
}

/// boxes 是白板这一帧给的位置（单位物理像素），除以 dpr 就是 egui 的点。卡片在视野外就不画。
/// covered：指针下最上面一层不是白板（聊天、工具条、导航、浮条盖在卡上）——按在它们身上不算按在卡里。
pub fn show(ctx: &egui::Context, theme: &kb_theme::Theme, e: &mut Edit, boxes: Option<&EditBox>, covered: bool, dpr: f32) -> Ending {
    // 框画不出来（缩到看不清、拖出画面）：第一次摆出来之前先等（新卡的快照还在路上），摆过之后就收口——
    // 没有框 egui 拿不到焦点，留着编辑只会让键盘悬空。
    let Some(b) = boxes else { return if e.fresh { Ending::Keep } else { Ending::Commit } };
    let body_id = Id::unique("edit-body");
    let was_fresh = e.fresh;
    let mut jump_to_body = false;
    let title_resp = if !e.free {
        let title = field(ctx, "edit-title-area", &b.title, dpr, |ui, size| ui.add_sized(size, bare(TextEdit::singleline(&mut e.title)).hint_text(untitled_hint(theme, b.title.color)).id(Id::unique("edit-title"))));
        if std::mem::take(&mut e.fresh) {
            grab(&title);
        }
        // 标题里回车、Tab：跳到正文。
        if title.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab)) {
            jump_to_body = true;
        }
        Some(title)
    } else {
        None
    };
    let body = field(ctx, "edit-body-area", &b.body, dpr, |ui, size| ui.add_sized(size, bare(TextEdit::multiline(&mut e.body)).id(body_id)));
    if jump_to_body {
        grab(&body);
    } else {
        focus_once(&body, &mut e.fresh);
    }
    let title_has = title_resp.as_ref().is_some_and(|r| r.has_focus());
    let title_lost = title_resp.as_ref().is_some_and(|r| r.lost_focus());
    let focused = title_has || title_lost || body.has_focus() || body.lost_focus();
    if esc_focused(ctx, focused) {
        return Ending::Commit;
    }
    // 按在正编辑的这张卡自己身上（内边距、输入框之间的空隙）：egui 点到没有控件的地方会把焦点放掉，
    // 但这不是"点到外面"——白板那边（board_input.rs on_editing_card）同样不收口；这里也不收，把光标放回正文，空的新卡才不会被当成编辑完而删掉。
    let pressed_in_card = !covered && ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| inside(b.card, dpr, p)));
    if pressed_in_card {
        if !title_has && !body.has_focus() {
            grab(&body);
        }
        return Ending::Keep;
    }
    // 失焦（例如点进 AI 聊天框或导航栏）自动提交释放编辑态，排除标题↔正文内部切换和刚打开的首帧。
    if !was_fresh && !jump_to_body && ((title_lost && !body.has_focus()) || (body.lost_focus() && !title_has)) {
        return Ending::Commit;
    }
    Ending::Keep
}

/// 屏幕点 p（egui 的点）落没落在卡的矩形 card（物理像素）里。
fn inside(card: kb_scene::draw::Rect, dpr: f32, p: egui::Pos2) -> bool {
    let r = card.map(|v| v / dpr);
    p.x >= r[0] && p.x < r[2] && p.y >= r[1] && p.y < r[3]
}

/// 在 slot 的位置放一个无框输入框；字号、字重、颜色跟着卡片上同一段文字（egui_layer::field）。
fn field(ctx: &egui::Context, name: &str, slot: &Slot, dpr: f32, add: impl FnOnce(&mut egui::Ui, [f32; 2]) -> egui::Response) -> egui::Response {
    let r = slot.rect.map(|v| v / dpr);
    crate::egui_layer::field(ctx, name, [r[0], r[1]], slot.color, slot.size / dpr, slot.weight, |ui| add(ui, [(r[2] - r[0]).max(1.0), (r[3] - r[1]).max(1.0)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P0-1 & B23：切页或退出时 `Editing::into_requests()` 与普通结束编辑共用同一套保存规则：
    /// 普通卡打包 Patch、自由文字重算高度、已删连线的批注不把线连回来。
    #[test]
    fn edit_into_requests_flushes_title_and_body_changes() {
        let theme = kb_theme::load(&[]).unwrap();
        let snap = Snapshot::default();
        let unchanged = Edit::new(Uid(1), Uid(2), "原标题".into(), "原正文".into(), false);
        assert!(unchanged.into_requests(&theme, &snap).is_empty(), "未改动不应产生多余写入");

        let mut edited = Edit::new(Uid(1), Uid(2), "原标题".into(), "原正文".into(), false);
        edited.title = "新标题".into();
        edited.body = "新正文".into();
        let reqs = edited.into_requests(&theme, &snap);
        assert_eq!(reqs.len(), 2, "标题和正文同时修改：一次正文 Rewrite + 并进同一次撤销的 Retitle");
        assert!(matches!(&reqs[1], Request::Retitle { title, join: true, .. } if title == "新标题"));
        match &reqs[0] {
            Request::Rewrite { node, old, new, .. } => assert_eq!((*node, old.as_str(), new.as_str()), (Uid(2), "原正文", "新正文")),
            _ => panic!("应产出 Request::Rewrite"),
        }

        // 线在快照里已被删掉时，退出收口不应补发 Connect 把线重新连回来。
        let key = kb_scene::edge_hit::EdgeKey { from: Uid(1), to: Uid(2), ty: "supports".into() };
        let mut note_edit = crate::note_edit::NoteEdit::new(key, None);
        note_edit.line.text = "补充说明".into();
        assert!(Editing::Note(note_edit).into_requests(&theme, &snap).is_empty(), "已删连线不应被退出收口重建");
    }

    /// T8：新建的空卡一收口就删；所以按在这张卡自己身上不能收口（`is_card`），别的卡才收口。
    #[test]
    fn pressing_the_card_being_edited_keeps_the_edit_open() {
        let mut e = Edit::new(Uid(1), Uid(2), String::new(), String::new(), false);
        e.created = true;
        let theme = kb_theme::load(&[]).unwrap();
        let editing = Editing::Card(e);
        assert!(editing.is_card(Uid(1)) && !editing.is_card(Uid(3)));
        let reqs = editing.into_requests(&theme, &Snapshot::default());
        assert!(matches!(reqs.as_slice(), [Request::Discard(n)] if *n == Uid(2)), "空的新卡收口 = 删除，所以拖它之前不能收口");
    }

    /// 按在正编辑的卡自己身上、输入框外面（内边距）：egui 把焦点放掉，但编辑不收口、光标回到正文；按在卡外面才收口。
    #[test]
    fn pressing_card_padding_keeps_editing_but_outside_commits() {
        let theme = kb_theme::load(&[]).unwrap();
        let ctx = egui::Context::default();
        let slot = |rect| Slot { rect, size: 16.0, weight: 400.0, color: [0.0, 0.0, 0.0, 1.0] };
        let b = EditBox { card: [0.0, 0.0, 200.0, 100.0], title: slot([20.0, 20.0, 180.0, 40.0]), body: slot([20.0, 40.0, 180.0, 80.0]) };
        let mut e = Edit::new(Uid(1), Uid(2), String::new(), String::new(), true);
        let frame = |events: Vec<egui::Event>, e: &mut Edit| {
            let raw = egui::RawInput { events, ..Default::default() };
            let mut end = Ending::Keep;
            let mut out = ctx.run_pass(raw, |c| end = show(c, &theme, e, Some(&b), false, 1.0));
            out.textures_delta.clear();
            end
        };
        let click = |x: f32, y: f32| {
            let pos = egui::pos2(x, y);
            let button = egui::PointerButton::Primary;
            vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button, pressed: true, modifiers: Default::default() }, egui::Event::PointerButton { pos, button, pressed: false, modifiers: Default::default() }]
        };
        for _ in 0..3 {
            frame(vec![], &mut e);
        }
        assert!(frame(click(5.0, 5.0), &mut e) == Ending::Keep, "按在卡的内边距上不收口");
        assert!(frame(vec![], &mut e) == Ending::Keep);
        assert!(frame(click(500.0, 500.0), &mut e) == Ending::Commit, "按在卡外面才收口");
    }
}
