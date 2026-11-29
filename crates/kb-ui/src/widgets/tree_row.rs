//! 树形选择弹层的行，和"点开选一项"的钮。行左对齐：缩进、折叠箭头位（没有子项也留着，名字才对得齐）、
//! 可选图标、名字，右端一段淡字（所在位置）。箭头单独可点，点了发 Clicked(id.part("fold"))，点别处发 Clicked(id)。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, ui::Ui};

pub struct TreeRow<'a> {
    /// 缩进（物理像素）。
    pub indent: f32,
    /// 有子项：现在是否展开。
    pub fold: Option<bool>,
    pub icon: Option<Icon>,
    pub name: &'a str,
    pub note: &'a str,
    /// 现在正用着的那一项（稳定的选中样子）。
    pub selected: bool,
    /// 键盘 / 指针停着的那一行（右边预览的就是它）。
    pub cursor: bool,
}

impl Ui<'_> {
    /// 返回指针是否在这一行上。
    pub fn tree_row(&mut self, id: Id, rect: Rect, row: &TreeRow) -> bool {
        let d = self.dpr;
        if row.cursor && !row.selected {
            let s = self.look("tree_cursor", 0);
            self.draw_box(id.part("cursor"), rect, &s);
        }
        let side = self.size("icon")[0];
        let x = rect[0] + row.indent + self.look("list_item", 0).padding * d / 2.0;
        let fold_r = [x, rect[1], x + side, rect[3]];
        // 箭头先登记：同一层里先认领指针的赢，点箭头才不会连行一起点。
        let fold = row.fold.map(|_| self.interact(id.part("fold"), fold_r, true));
        let flags = Flags { selected: row.selected, disabled: false };
        let (r, drawn, s) = self.pressable(id, rect, "list_item", flags);
        let color = s.title.color.alpha(s.title.opacity * s.opacity);
        let pad = s.padding * d;
        if let Some(open) = row.fold {
            let note = self.look("tree_note", 0);
            let glyph = if open { Icon::ChevronDown } else { Icon::ChevronRight };
            self.draw_icon(glyph, fold_r, note.title.color.alpha(note.title.opacity));
        }
        let mut left = fold_r[2] + pad / 2.0;
        if let Some(icon) = row.icon {
            self.draw_icon(icon, [left, drawn[1], left + side, drawn[3]], color);
            left += side + pad / 2.0;
        }
        let mut right = drawn[2] - pad;
        if !row.note.is_empty() {
            let note = self.look("tree_note", 0);
            let room = (right - left) * 0.5;
            self.draw_text([right - room, drawn[1], right, drawn[3]], 0.0, row.note, &note.title, note.opacity, Align::Start);
            right -= room + pad / 2.0;
        }
        self.draw_text([left, drawn[1], right, drawn[3]], 0.0, row.name, &s.title, s.opacity, Align::Start);
        match fold {
            Some(f) if f.clicked => self.emit(Event::Clicked(id.part("fold"))),
            _ if r.clicked => self.emit(Event::Clicked(id)),
            _ => {}
        }
        r.hover || fold.is_some_and(|f| f.hover)
    }

    /// 写着当前选项名、右端带向下箭头的钮（外观同部件 button）。
    pub fn drop_button(&mut self, id: Id, rect: Rect, label: &str, open: bool) {
        let (r, drawn, s) = self.pressable(id, rect, "button", Flags { selected: open, disabled: false });
        let pad = s.padding * self.dpr;
        let side = self.size("icon")[0];
        let end = drawn[2] - pad;
        self.draw_text([drawn[0] + pad, drawn[1], end - side - pad / 2.0, drawn[3]], 0.0, label, &s.title, s.opacity, Align::Start);
        self.draw_icon(Icon::ChevronDown, [end - side, drawn[1], end, drawn[3]], s.title.color.alpha(s.title.opacity * s.opacity));
        if r.clicked {
            self.emit(Event::Clicked(id));
        }
    }

    /// 让可滚区域里 [top, bottom]（内容坐标，物理像素）这一段露出来（键盘移到屏外的行时）。
    pub fn scroll_into(&mut self, id: Id, top: f32, bottom: f32, view: f32) {
        let at = self.st.scroll.get(&id).copied().unwrap_or(0.0);
        self.st.scroll.insert(id, at.min(top).max(bottom - view));
    }
}
