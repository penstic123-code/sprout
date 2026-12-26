//! 书架的右键管理菜单与行内单行输入（改书名 / 设分类）：
//! 右键一本书弹出 `PopMenu`（打开 / 改书名 / 标为在读 / 标为已读 / 设分类… / 归档(或移出归档) / 删书）；
//! 改书名和设分类复用全程序统一的单行 `LineEdit`（回车、Esc、点到外面保存收尾）。

use kb_domain::Id;
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Icon, Ui, id::Id as UiId};
use serde_json::json;

use super::data::{Book, BookStatus};
use crate::{
    egui_layer::{Ending, LineEdit, line_field},
    ops::Request,
    overlays::{Effect, PageIn},
    pop_menu::{PopMenu, Row, column},
};

fn id(part: &str) -> UiId {
    UiId::new("read_shelf").part(part)
}

#[derive(Clone, Copy, Debug)]
enum ShelfAct {
    Open(Id),
    Rename(Id),
    SetStatus(Id, Option<&'static str>),
    EditCategory(Id),
    Delete(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditKind {
    Title,
    Category,
}

struct ShelfEdit {
    book: Id,
    kind: EditKind,
    line: LineEdit,
    anchor: Rect,
    rect: Option<Rect>,
}

impl ShelfEdit {
    fn new(book: Id, kind: EditKind, was: String, anchor: Rect) -> Self {
        let line = match kind {
            EditKind::Title => LineEdit::new(was).selecting(),
            EditKind::Category => LineEdit::new(was).selecting(),
        };
        Self { book, kind, line, anchor, rect: None }
    }

    fn into_request(self) -> Option<Request> {
        let trimmed = self.line.text.trim();
        let was = self.line.was.trim();
        match self.kind {
            EditKind::Title => (!trimmed.is_empty() && trimmed != was).then(|| Request::act("patch", json!({ "node": self.book, "title": trimmed }))),
            EditKind::Category => {
                if trimmed == was {
                    return None;
                }
                if trimmed.is_empty() {
                    Some(Request::act("set_property", json!({ "node": self.book, "key": "book_category" })))
                } else {
                    Some(Request::SetProps { nodes: vec![self.book], props: vec![("book_category".into(), trimmed.to_string())] })
                }
            }
        }
    }
}

pub(super) struct ShelfMenu {
    menu: PopMenu<ShelfAct, ()>,
    edit: Option<ShelfEdit>,
    anchor: Option<(Id, Rect)>,
}

impl Default for ShelfMenu {
    fn default() -> Self {
        Self { menu: PopMenu::new("read_shelf_menu"), edit: None, anchor: None }
    }
}

impl ShelfMenu {
    pub fn is_open(&self) -> bool {
        self.menu.is_open()
    }

    pub fn editing(&self) -> bool {
        self.edit.is_some()
    }

    pub fn escape(&mut self) -> bool {
        self.menu.close() || self.edit.take().is_some()
    }

    pub fn blur(&mut self) {
        self.menu.close();
        self.edit = None;
    }

    #[cfg(feature = "shots")]
    pub fn menu_rect(&self) -> Option<Rect> {
        self.menu.rect()
    }

    pub fn open(&mut self, at: [f32; 2], book: &Book, book_rect: Rect) {
        self.edit = None;
        self.anchor = Some((book.id, book_rect));
        let mut rows = vec![
            Row { act: ShelfAct::Open(book.id), icon: Some(Icon::Book), label: "打开".into(), selected: false },
            Row { act: ShelfAct::Rename(book.id), icon: Some(Icon::Pen), label: "改书名".into(), selected: false },
        ];
        if book.status != BookStatus::Reading {
            rows.push(Row { act: ShelfAct::SetStatus(book.id, Some("reading")), icon: Some(Icon::Play), label: "标为在读".into(), selected: false });
        }
        if book.status != BookStatus::Finished {
            rows.push(Row { act: ShelfAct::SetStatus(book.id, Some("finished")), icon: Some(Icon::Check), label: "标为已读".into(), selected: false });
        }
        rows.push(Row { act: ShelfAct::EditCategory(book.id), icon: Some(Icon::Folder), label: "设分类…".into(), selected: false });
        if book.status == BookStatus::Archived {
            rows.push(Row { act: ShelfAct::SetStatus(book.id, None), icon: Some(Icon::Reset), label: "移出归档".into(), selected: false });
        } else {
            rows.push(Row { act: ShelfAct::SetStatus(book.id, Some("archived")), icon: Some(Icon::Inbox), label: "归档".into(), selected: false });
        }
        rows.push(Row { act: ShelfAct::Delete(book.id), icon: Some(Icon::Trash), label: "删书".into(), selected: false });
        self.menu.open([at[0], at[1], at[0], at[1]], column(rows), None, ());
    }

    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, d: f32, area: Rect, rects: &[(Id, Rect)]) {
        self.menu.frame(ui, theme, d, area);
        let Some(edit) = &mut self.edit else { return };
        if let Some(&(_, rc)) = rects.iter().find(|&&(bid, _)| bid == edit.book) {
            edit.anchor = rc;
        }
        let s = theme.ui_style("plan_item", &[]);
        let [w, h] = s.size.map(|v| v * d);
        let margin = theme.ui.read.head[0] * d;
        let gap = theme.ui.read.tool_gap * d;
        let min_x = area[0] + margin;
        let max_x = (area[2] - margin - w).max(min_x);
        let x = ((edit.anchor[0] + edit.anchor[2] - w) * 0.5).clamp(min_x, max_x);
        let max_y = (area[3] - margin - h).max(area[1] + margin);
        let below = edit.anchor[3] + gap;
        let y = if below <= max_y { below } else { (edit.anchor[1] - gap - h).clamp(area[1] + margin, max_y) };
        let box_r = [x, y, x + w, y + h];
        ui.surface(id("edit_box"), box_r, "plan_item");
        let pad = s.padding * d;
        edit.rect = Some([box_r[0] + pad, box_r[1], box_r[2] - pad, box_r[3]]);
    }

    pub fn handle(&mut self, events: &[Event], books: &[Book], out: &mut Vec<Request>, effects: &mut Vec<Effect>) -> Option<Id> {
        let (act, _) = self.menu.handle(events)?;
        match act {
            ShelfAct::Open(bid) => return Some(bid),
            ShelfAct::Rename(bid) => {
                if let Some(b) = books.iter().find(|b| b.id == bid) {
                    let anchor = self.anchor.filter(|(id, _)| *id == bid).map_or([0.0; 4], |(_, r)| r);
                    self.edit = Some(ShelfEdit::new(bid, EditKind::Title, b.title.clone(), anchor));
                }
            }
            ShelfAct::EditCategory(bid) => {
                if let Some(b) = books.iter().find(|b| b.id == bid) {
                    let anchor = self.anchor.filter(|(id, _)| *id == bid).map_or([0.0; 4], |(_, r)| r);
                    self.edit = Some(ShelfEdit::new(bid, EditKind::Category, b.category.clone().unwrap_or_default(), anchor));
                }
            }
            ShelfAct::SetStatus(bid, Some(val)) => {
                out.push(Request::SetProps { nodes: vec![bid], props: vec![("book_status".into(), val.into())] });
            }
            ShelfAct::SetStatus(bid, None) => {
                out.push(Request::act("set_property", json!({ "node": bid, "key": "book_status" })));
            }
            ShelfAct::Delete(bid) => {
                out.push(Request::act("delete", json!({ "nodes": [bid] })));
                effects.push(Effect::Notice("已删除".into()));
            }
        }
        None
    }

    pub fn field(&mut self, ctx: &egui::Context, f: &PageIn, out: &mut Vec<Request>) {
        let Some(edit) = &mut self.edit else { return };
        let Some(rect) = edit.rect else { return };
        let (name, hint) = match edit.kind {
            EditKind::Title => ("read_shelf_rename", "输入书名，回车确认"),
            EditKind::Category => ("read_shelf_category", "输入分类（留空清除），回车确认"),
        };
        let resp = line_field(ctx, name, rect, f.theme, f.dpr, "plan_item", |ui, size| {
            edit.line.edit(ui, size, name, |t| t.hint_text(hint))
        });
        if edit.line.end(ctx, &resp) == Ending::Commit
            && let Some(done) = self.edit.take()
            && let Some(req) = done.into_request()
        {
            out.push(req);
        }
    }
}
