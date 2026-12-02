//! 白板上新建东西：卡、自由文字、子白板、表格、传送门。落脚（落进哪个框、远看时镜头飞近）只有 `land` 一处，几种新建共用。

use std::collections::HashSet;

use kb_domain::Id;

use crate::{board_page::BoardPage, ops::Request, page::Cx};

impl BoardPage {
    /// 新建东西前的落脚（卡、白板、表格、传送门同一条）：镜头停下，远看（不是卡片级）时平滑飞到卡片级、对准 pos（主人：不许瞬间跳近），好在上面写字；
    /// 返回（当前空间，落进的框或当前空间）：pos 在展开的框里就进那个框（ids 和它们里面的不算，选中的东西要收进新框时用）。没有知识库窗口时 None。
    fn land(&mut self, cx: &mut Cx, pos: [f64; 2], ids: &HashSet<Id>) -> Option<(Option<Id>, Option<Id>)> {
        let area = self.board_area(cx);
        let l = cx.live.as_deref_mut()?;
        l.stage.camera.cancel();
        let (here, at) = (l.stage.camera.here(), l.stage.view.to_screen(pos).map(|v| v as f32));
        if l.stage.board.lod() != kb_theme::Lod::Card {
            let now = l.start.elapsed().as_secs_f64();
            l.stage.camera.fly_to(&l.stage.view, pos, cx.theme.lod.label_to_card * cx.theme.view.create_over, area, now, cx.theme);
            l.window.request_redraw();
        }
        Some((here, Self::landing(&l.stage.board, at, ids, here)))
    }

    /// 建好后（Created 回来时）进入编辑。pos 是当前空间的坐标；落在展开的框里就进那个框（`land`，和拖进文件同一个判断）。
    /// 卡片级时镜头不动；远看时镜头飞近（`land`）。飞近后编辑照常（board_page.rs 的"离开"只看卡还在不在当前空间里）。
    /// kind：功能名，None 是普通卡；自由文字（TEXT）先用皮肤的默认大小（一行高），保存时按正文写尺寸。
    pub fn create_at(&mut self, cx: &mut Cx, pos: [f64; 2], kind: Option<&'static str>, style: Option<String>) {
        let Some((here, into)) = self.land(cx, pos, &HashSet::new()) else { return };
        _ = cx.out.send(Request::Create { pos, here, into, kind, style });
    }

    /// 工具条的"白板"放置工具：在点击位置 pos 新建一块子白板（落在子白板内则嵌套进去，ops.rs `Request::Frame`，一次撤销），建好直接进改名。
    /// 有选中的卡 / 框就把它们收进这块新框（框落在它们正中），没有就是空白框；框外点的位置只决定嵌在哪一层，选中的自己和里面的不算。
    pub fn create_board_at(&mut self, cx: &mut Cx, pos: [f64; 2]) {
        let ids: HashSet<Id> = self.gesture.sel.cards().clone();
        let Some((here, into)) = self.land(cx, pos, &ids) else { return };
        let mut ids: Vec<Id> = ids.into_iter().collect();
        ids.sort();
        cx.out.send(Request::Frame { ids, here, into, at: pos });
    }

    /// 工具条的"表格"放置工具：在点击位置 pos 新建一个可编辑表格组件（3 列 × 2 行，点格子即改、点 + 加行列），落在展开的框里就进那个框，和卡片同一个判断。
    pub fn create_sheet_at(&mut self, cx: &mut Cx, pos: [f64; 2]) {
        let Some((here, into)) = self.land(cx, pos, &HashSet::new()) else { return };
        cx.out.send(Request::act("new_sheet", serde_json::json!({ "pos": pos, "here": here, "into": into })));
    }

    /// 工具条的"传送门"放置工具：在点击位置 pos 放下指向已选目的地 `portal_target` 的传送门组件（落在展开的框里就进那个框，一次撤销）。
    pub fn create_portal_at(&mut self, cx: &mut Cx, pos: [f64; 2]) {
        let Some(to) = self.portal_target.take() else { return };
        let Some((here, into)) = self.land(cx, pos, &HashSet::new()) else { return };
        cx.out.send(Request::act("new_portal", serde_json::json!({ "to": to, "pos": pos, "here": here, "into": into })));
    }

    /// 新建一张卡（N、底部工具条的"卡片"钮）：用工具条当前的卡面（toolbar.rs `card_style`），落在光标处（光标不在白板上——比如在工具条上——就在白板露出来的中间），
    /// 和工具条卡片工具同一条建卡的路（`create_at`），建好马上可打字。颜色、卡面之后可以在浮条里换。
    pub fn new_card(&mut self, cx: &mut Cx) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref() else { return };
        let inside = |p: &[f64; 2]| p[0] >= area[0] && p[0] < area[2] && p[1] >= area[1] && p[1] < area[3];
        let on_board = l.cursor.filter(inside).filter(|p| self.ui.top([p[0] as f32, p[1] as f32]) == kb_ui::Layer::BASE);
        let at = on_board.unwrap_or([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]);
        let pos = l.stage.view.to_world(at);
        let style = self.toolbar.card_style(cx.theme);
        self.create_at(cx, pos, None, style);
    }
}
