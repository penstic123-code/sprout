//! 白板上的镜头和跳转：搜索跳到一张卡、Esc、飞进 / 飞出框（camera.rs 管路径和换坐标系）、聚焦开关、
//! 聊天栏点预览时聚焦一块区域（放大不超过 [view] reading，和搜索跳转同一条）、Ctrl+L 整理当前空间；外加"当前视口所在的区域"这条规则（只在要用时算）。

use kb_domain::{Id, Snapshot};

use crate::{board_page::BoardPage, ops::Request, page::Cx, stage::Stage};

impl BoardPage {
    /// 搜索结果选了一条：选中它的卡，路径设到它所在的框，相机对准它、放大到能看清卡片。
    pub fn jump(&mut self, cx: &mut Cx, node: Id) {
        let reading = cx.theme.view.reading;
        let Some(l) = cx.live.as_deref_mut() else { return };
        // 按白板正在画的那份快照找（路径要和画出来的空间一致）。
        let s = &mut l.stage;
        let Some(c) = s.board.drawn() else { return };
        let Some(inst) = c.snap.instances.iter().find(|i| i.node == node) else { return };
        self.gesture.selected = [inst.id].into();
        let zoom = s.view.zoom.max(reading);
        s.camera.show(inst.id, zoom, &mut s.view, &c.snap);
        self.search.close();
    }

    /// 打开一块演示板（框实例 frame）：路径设成进到它里面，镜头让板里的卡占露出来的白板的 `[ai_demo] fill`（design/ai-demo.md「镜头跟随」）。
    pub fn open_demo(&mut self, cx: &mut Cx, frame: Id) {
        let (fill, area) = (cx.theme.ai_demo.fill as f64, self.board_area(cx));
        let Some(l) = cx.live.as_deref_mut() else { return };
        let s = &mut l.stage;
        let Some(c) = s.board.drawn() else { return };
        s.camera.open(frame, fill, area, &mut s.view, c);
        self.gesture.selected.clear();
    }

    /// 打开聊天演示条上的那块板（步骤块的 board）：演示板和子白板经相机路径进到框里，根空间的白板聚焦那块区域。返回它落在哪个空间。
    pub fn open_board(&mut self, cx: &mut Cx, board: Id) -> Option<kb_domain::board::Space> {
        let (space, _) = kb_domain::board::space(cx.snap, board)?;
        let here = cx.live.as_deref().and_then(|l| l.stage.camera.here());
        match space {
            kb_domain::board::Space::Frame { frame, .. } if here != Some(frame) => self.open_demo(cx, frame),
            kb_domain::board::Space::Root(region) if here.is_some() || self.region_now(cx) != Some(region) => self.focus_region(cx, region),
            _ => {}
        }
        Some(space)
    }

    /// 演示条上点了一步（design/ai-demo.md「步骤片」）：打开那块板，镜头飞到这一步的卡（同一空间里它们的实例的中心，缩放不变），
    /// 再重放这一步的出场（只是画面，不改数据；同 AI 落卡一个入口 ai_motion.rs `drop`）。
    /// 镜头这一轮只归一个主人：用户点了步骤片就是用户接手，停跟这一轮剩下的部分（"跟随"钮接着跟）。
    pub fn show_step(&mut self, cx: &mut Cx, board: Id, cards: &[Id]) {
        self.ai.stop();
        let Some(space) = self.open_board(cx, board) else { return };
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let insts: Vec<&kb_domain::Instance> = cx.snap.instances.iter().filter(|i| cards.contains(&i.node) && i.region == space.region() && i.parent == space.parent()).collect();
        if insts.is_empty() {
            return;
        }
        let n = insts.len() as f64;
        let center = [insts.iter().map(|i| i.pos[0]).sum::<f64>() / n, insts.iter().map(|i| i.pos[1]).sum::<f64>() / n];
        let now = l.start.elapsed().as_secs_f64();
        l.stage.camera.fly_to(&l.stage.view, center, l.stage.view.zoom, area, now, cx.theme);
        self.ai_motion.drop(insts.iter().map(|i| i.id), l.stage.view.zoom, cx.theme);
        l.window.request_redraw();
    }

    /// 露出来的白板中心落在的区域（根空间）。
    fn region_now(&self, cx: &Cx) -> Option<Id> {
        let l = cx.live.as_deref()?;
        region_here(cx.snap, &l.stage, self.board_area(cx)[0])
    }

    /// Esc（盖层页开着时键盘不到这里，交给那一页的 `Overlay::back`）：编辑页开着就关上它（从聚焦看展开的就回到聚焦看）；聚焦看开着就飞回原位；托盘开着就收起；聚焦就返回上一层聚焦；树状图开着就关；连线中取消连线；右键菜单开着就收起、浮条展开着就回一级；
    /// 还有选中的就清掉选中；都没有才飞出一层框。
    pub fn escape(&mut self, cx: &mut Cx) {
        // 编辑页开着时 Esc 先关它，再是聚焦看，再是播放（在子框里先退出这一层）。
        if self.page.close() || self.focus.close() || self.play_view.escape() {
        } else if self.tray.close() {
        } else if self.spot.active() {
            let h = Self::here(cx);
            self.spot.back(cx.snap, cx.theme, h);
        } else if self.tree.on {
            self.tree.toggle();
        } else if self.sketch.tool.places() {
            // 拿着卡片 / 文字工具：放下，回到选取。
            self.sketch.tool = kb_scene::ui::InkTool::Select;
            self.toolbar.dismiss();
        } else if self.linking.take().is_some() || self.menu.close() || self.float.back() {
        } else if !self.gesture.selected.is_empty() {
            self.gesture.selected.clear();
        } else if let Some(depth) = cx.live.as_deref().map(|l| l.stage.camera.path().len()).filter(|&d| d > 0) {
            self.fly_out(cx, depth - 1);
        }
        if let Some(l) = cx.live.as_deref() {
            l.window.request_redraw();
        }
    }

    /// 退到第 level 层（Esc、点面包屑）。
    pub fn fly_out(&mut self, cx: &mut Cx, level: usize) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        l.stage.fly_out(level, area, self.shown(l.stage.camera.here()), now, cx.theme);
        l.window.request_redraw();
    }

    /// 双击框：飞进去。
    pub fn fly_in(&mut self, cx: &mut Cx, frame: Id) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        l.stage.fly_in(frame, area, self.shown(l.stage.camera.here()), now, cx.theme);
        l.window.request_redraw();
    }

    /// 聚焦按钮 / F 键：没在聚焦就聚焦选中的那一张，在聚焦就退出。
    pub fn toggle_focus(&mut self, cx: &mut Cx) {
        if self.tree.on {
            return;
        }
        let h = Self::here(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.cancel();
        if self.spot.active() {
            self.spot.exit();
        } else if let [inst] = self.gesture.selected.iter().copied().collect::<Vec<_>>()[..] {
            self.spot.enter(inst, cx.snap, cx.theme, h);
        }
    }

    /// Ctrl+L：整理当前空间。在框里整理框里的卡；在根空间整理选中的卡所在的区域（没选就整理视野中心的区域）。选中的卡钉住不动。
    /// 聚焦、树状图中不整理：它们从不改动保存的位置，看不见的卡被挪走也说不清。
    pub fn arrange(&mut self, cx: &mut Cx) {
        let side = self.board_area(cx)[0];
        let Some(l) = cx.live.as_deref() else { return };
        if self.spot.active() || self.tree.on {
            return;
        }
        let space = l.stage.camera.here();
        let pinned: Vec<Id> = self.gesture.selected.iter().copied().collect();
        let picked = cx.snap.instances.iter().find(|i| pinned.contains(&i.id) && i.parent == space).map(|i| i.region);
        if let Some(region) = picked.or_else(|| region_here(cx.snap, &l.stage, side)) {
            cx.out.send(Request::Arrange { space, region, pinned, spacing: cx.theme.layout.spacing });
        }
    }

    /// 白板聚焦到一块区域：先回根空间（区域按世界坐标取景），再整块放进聊天栏右边露出来的地方。
    pub fn focus_region(&mut self, cx: &mut Cx, region: Id) {
        let side = self.board_area(cx)[0];
        let Some(l) = cx.live.as_deref_mut() else { return };
        fit_region(&mut l.stage, cx.snap, cx.theme, cx.space.geometry, region, side);
    }
}

/// 回到根空间、对准一块区域（整块放进露出来的白板，放大不超过 [view] reading）：`focus_region` 和 AI 这一轮的目标是根空间的白板时（ai_board.rs）共用。
pub fn fit_region(s: &mut Stage, snap: &Snapshot, theme: &kb_theme::Theme, geometry: kb_layout::space::Geometry, region: Id, side: f64) {
    let margin = theme.ui_style("chat", &[]).padding as f64;
    s.camera.home();
    let size = [s.view.size[0] - side, s.view.size[1]];
    let v = crate::chat::preview::fit(snap, theme, geometry, region, size, margin * s.view.dpr * 2.0, 0.0, s.view.dpr, theme.view.reading);
    s.view.zoom = v.zoom;
    s.view.pan = [v.pan[0] + side, v.pan[1]];
}

/// 当前视口所在的区域：露出来的白板（聊天栏 side 右边）中心落在哪块（`Snapshot::region_at`）。
/// 只在要用时算（发消息、整理），不每帧算。
pub fn region_here(snap: &Snapshot, stage: &Stage, side: f64) -> Option<Id> {
    let v = &stage.view;
    snap.region_at(stage.camera.here(), v.to_world([(side + v.size[0]) / 2.0, v.size[1] / 2.0]))
}
