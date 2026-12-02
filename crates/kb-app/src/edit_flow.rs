//! 白板上编辑的开始与保存：卡片、区域名改名开始，保存并结束。输入框本身在 edit.rs，这里只管"开哪一个、存哪一个"。

use kb_domain::Id;

use crate::{
    board_page::BoardPage,
    canvas::TEXT,
    edit::{Edit, Editing},
    page::Cx,
};

impl BoardPage {
    /// 区域改名：缓冲区放现在的名字（无标题的区域是空串），写回和卡片改标题同一条 Retitle。
    pub fn start_rename(&mut self, cx: &mut Cx, inst: Id) {
        let Some(i) = cx.snap.instance(inst) else { return };
        let Some(n) = cx.snap.nodes.get(&i.node) else { return };
        let (node, title) = (i.node, n.title.clone());
        self.finish_edit(cx);
        self.gesture.sel.set([inst]);
        self.editing = Some(Editing::Name(crate::name_edit::NameEdit::new(inst, node, title)));
    }

    pub fn start_edit(&mut self, cx: &mut Cx, inst: Id) {
        let snap = cx.snap;
        let Some(i) = snap.instances.iter().find(|i| i.id == inst) else { return };
        let Some(n) = snap.nodes.get(&i.node) else { return };
        let (node, title, body, free) = (i.node, n.title.clone(), n.body.clone(), n.kind == TEXT);
        // 正在编辑的别的卡先保存：编辑只有一个槽，直接覆盖会丢掉没存的字。
        self.finish_edit(cx);
        self.gesture.sel.set([inst]);
        self.editing = Some(Editing::Card(Edit::new(inst, node, title, body, free)));
    }

    /// 保存并结束编辑（卡、批注或表格格子）：与切页 / 关窗收口共用同一套 `Editing::into_requests`。
    pub fn finish_edit(&mut self, cx: &mut Cx) {
        if let Some(e) = self.editing.take() {
            for r in e.into_requests(cx.theme, cx.snap) {
                cx.out.send(r);
            }
        }
    }
}
