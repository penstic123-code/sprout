//! 白板上新建东西：卡、自由文字、子白板、表格、传送门。落脚（落进哪个框、远看时镜头飞近）只有 `land` 一处，几种新建共用。

use std::collections::HashSet;

use kb_domain::Id;
use kb_scene::ui::InkTool;

use crate::{board_page::BoardPage, canvas::TEXT, ops::Request, page::Cx};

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

    /// 光标在白板露出来的底座上时返回其世界坐标与 `true`，否则返回白板可见区域中心的世界坐标与 `false`。
    pub(crate) fn board_cursor_world(&self, cx: &Cx) -> Option<([f64; 2], bool)> {
        let area = self.board_area(cx);
        let l = cx.live.as_deref()?;
        let inside = |p: &[f64; 2]| p[0] >= area[0] && p[0] < area[2] && p[1] >= area[1] && p[1] < area[3];
        let on_board = l.cursor.filter(inside).filter(|p| self.ui.top([p[0] as f32, p[1] as f32]) == kb_ui::Layer::BASE);
        let at = on_board.unwrap_or([(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]);
        Some((l.stage.view.to_world(at), on_board.is_some()))
    }

    /// 建好后（Created 回来时）进入编辑。pos 是当前空间的坐标；落在展开的框里就进那个框（`land`，和拖进文件同一个判断）。
    /// 卡片级时镜头不动；远看时镜头飞近（`land`）。飞近后编辑照常（board_page.rs 的"离开"只看卡还在不在当前空间里）。
    /// kind：功能名，None 是普通卡。不写尺寸：宽是皮肤的，高跟内容（kb-scene fit.rs）。
    pub fn create_at(&mut self, cx: &mut Cx, pos: [f64; 2], kind: Option<&'static str>, style: Option<String>) {
        self.create_with(cx, pos, kind, style, None, None, None, true);
    }

    /// 从起点卡拉线落到空白处时原子建卡、摆上去并连线，建好即进编辑。
    pub fn create_connected_at(&mut self, cx: &mut Cx, pos: [f64; 2], from: Id, style: Option<String>) {
        self.create_with(cx, pos, None, style, None, None, Some(from), true);
    }

    /// 统一下发建卡请求（空卡进编辑、拉线连着建卡、剪贴板文字粘贴成卡共用）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create_with(
        &mut self,
        cx: &mut Cx,
        pos: [f64; 2],
        kind: Option<&'static str>,
        style: Option<String>,
        title: Option<String>,
        body: Option<String>,
        from: Option<Id>,
        enter_edit: bool,
    ) {
        let Some((here, into)) = self.land(cx, pos, &HashSet::new()) else { return };
        _ = cx.out.send(Request::Create { pos, here, into, kind, style, title, body, from, enter_edit });
    }

    /// 剪贴板文字 / URL 直接贴上白板成卡：落在光标或白板正中，仅选中而不强行弹出编辑光标。
    pub fn paste_text(&mut self, cx: &mut Cx, title: String, body: String, pos: Option<[f64; 2]>) {
        let Some(pos) = pos.or_else(|| self.board_cursor_world(cx).map(|(at, _)| at)) else { return };
        let style = self.toolbar.card_style(cx.theme);
        self.create_with(cx, pos, None, style, Some(title), (!body.is_empty()).then_some(body), None, false);
    }

    /// 在 inst 右侧（连线卡）或下方（同级卡）生成下一张卡并立即进入编辑。
    pub fn spawn_neighbor_card(&mut self, cx: &mut Cx, inst: Id, connected: bool) {
        let Some(i) = cx.snap.instance(inst) else { return };
        let (node, parent, inst_pos) = (i.node, i.parent, i.pos);
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let drawn = l.stage.board.drawn();
        let Some(([w, h], _)) = crate::canvas::size_of(cx.theme, cx.snap, inst, drawn.map(|c| &c.spaces)) else { return };
        let gap = cx.space.geometry.pad * 2.0;
        let local_pos = if connected { [inst_pos[0] + w + gap, inst_pos[1]] } else { [inst_pos[0], inst_pos[1] + h + gap] };
        let here = l.stage.camera.here();
        let world_pos = if parent == here {
            local_pos
        } else {
            drawn.map_or_else(
                || kb_layout::space::Spaces::of(cx.snap, cx.space.geometry).convert(parent, here, local_pos),
                |c| c.spaces.convert(parent, here, local_pos),
            )
        };
        l.stage.camera.cancel();
        if l.stage.board.lod() != kb_theme::Lod::Card {
            let now = l.start.elapsed().as_secs_f64();
            l.stage.camera.fly_to(&l.stage.view, world_pos, cx.theme.lod.label_to_card * cx.theme.view.create_over, area, now, cx.theme);
            l.window.request_redraw();
        }
        let style = self.toolbar.card_style(cx.theme);
        _ = cx.out.send(Request::Create {
            pos: local_pos,
            here: parent,
            into: parent,
            kind: None,
            style,
            title: None,
            body: None,
            from: connected.then_some(node),
            enter_edit: true,
        });
    }

    /// 从底部工具条把创建工具拖到白板松手：当场在落点新建，并保持选取指针（不落入十字工具陷阱）。
    pub fn drop_create(&mut self, cx: &mut Cx, tool: InkTool, at: [f32; 2]) {
        self.sketch.tool = InkTool::Select;
        self.sketch.keep = None;
        if self.ui.top(at) != kb_ui::Layer::BASE {
            return;
        }
        let Some(l) = cx.live.as_deref() else { return };
        let pos = l.stage.view.to_world([f64::from(at[0]), f64::from(at[1])]);
        match tool {
            InkTool::Card => {
                let style = self.toolbar.card_style(cx.theme);
                self.create_at(cx, pos, None, style);
            }
            InkTool::Text => self.create_at(cx, pos, Some(TEXT), None),
            InkTool::Board => self.create_board_at(cx, pos),
            InkTool::Sheet => self.create_sheet_at(cx, pos),
            _ => {}
        }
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
        let Some((pos, _)) = self.board_cursor_world(cx) else { return };
        let style = self.toolbar.card_style(cx.theme);
        self.create_at(cx, pos, None, style);
    }
}
