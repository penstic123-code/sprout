//! 白板上的镜头和跳转：搜索跳到一张卡、Esc、飞进 / 飞出框（camera.rs 管路径和换坐标系）、聚焦开关、
//! 聊天栏点预览时聚焦一块区域、Ctrl+L 整理当前空间；外加"当前视口所在的区域"这条规则（只在要用时算）。

use kb_domain::{Id, Snapshot};

use crate::{board_page::BoardPage, ops::Request, page::Cx, stage::Stage};

impl BoardPage {
    /// 搜索结果选了一条：选中它的卡，路径设到它所在的框，相机对准它、放大到能看清卡片。
    pub fn jump(&mut self, cx: &mut Cx, node: Id) {
        let card = cx.theme.lod.label_to_card;
        let Some(l) = cx.live.as_deref_mut() else { return };
        // 按白板正在画的那份快照找（路径要和画出来的空间一致）。
        let Some(c) = l.stage.shown().cloned() else { return };
        let Some(inst) = c.snap.instances.iter().find(|i| i.node == node) else { return };
        self.gesture.selected = [inst.id].into();
        let s = &mut l.stage;
        let zoom = s.view.zoom.max(card * 1.5);
        s.camera.show(inst.id, zoom, &mut s.view, &c.snap, &mut s.board);
        self.bar.search.close();
    }

    /// Esc：在聚焦就返回上一层聚焦，否则飞出一层框。
    pub fn escape(&mut self, cx: &mut Cx) {
        if self.bar.spot.active() {
            let h = Self::here(cx);
            self.bar.spot.back(cx.snap, cx.theme, h);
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
        l.stage.fly_out(level, area, self.bar.shown(), now, cx.theme);
        l.window.request_redraw();
    }

    /// 双击框：飞进去。
    pub fn fly_in(&mut self, cx: &mut Cx, frame: Id) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        l.stage.fly_in(frame, area, self.bar.shown(), now, cx.theme);
        l.window.request_redraw();
    }

    /// 聚焦按钮 / F 键：没在聚焦就聚焦选中的那一张，在聚焦就退出。
    pub fn toggle_focus(&mut self, cx: &mut Cx) {
        if self.bar.tree.on {
            return;
        }
        let h = Self::here(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.cancel();
        if self.bar.spot.active() {
            self.bar.spot.exit();
        } else if let [inst] = self.gesture.selected.iter().copied().collect::<Vec<_>>()[..] {
            self.bar.spot.enter(inst, cx.snap, cx.theme, h);
        }
    }

    /// Ctrl+L：整理当前空间。在框里整理框里的卡；在根空间整理选中的卡所在的区域（没选就整理视野中心的区域）。选中的卡钉住不动。
    /// 聚焦、树状图中不整理：它们从不改动保存的位置，看不见的卡被挪走也说不清。
    pub fn arrange(&mut self, cx: &mut Cx) {
        let side = self.side_width(cx);
        let Some(l) = cx.live.as_deref() else { return };
        if self.bar.spot.active() || self.bar.tree.on {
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
        let side = self.side_width(cx);
        let theme = cx.theme;
        let margin = theme.ui_style("chat", &[]).padding as f64;
        let Some(l) = cx.live.as_deref_mut() else { return };
        let s = &mut l.stage;
        s.camera.home(&mut s.board);
        let size = [s.view.size[0] - side, s.view.size[1]];
        let v = crate::chat::preview::fit(cx.snap, theme, cx.space.geometry, region, size, margin * s.view.dpr * 2.0, 0.0, s.view.dpr, f64::INFINITY);
        s.view.zoom = v.zoom;
        s.view.pan = [v.pan[0] + side, v.pan[1]];
    }
}

/// 当前视口所在的区域：在框里就是框所在的区域；在根空间是露出来的白板（聊天栏 side 右边）中心最近的那张卡所在的区域。
/// 扫全部根实例：只在要用时算（发消息、整理），不每帧算。
pub fn region_here(snap: &Snapshot, stage: &Stage, side: f64) -> Option<Id> {
    if let Some(f) = stage.camera.here() {
        return snap.instances.iter().find(|i| i.id == f).map(|i| i.region);
    }
    let v = &stage.view;
    let x = (side + v.size[0]) / 2.0;
    let c = v.to_world([x, v.size[1] / 2.0]);
    let d2 = |p: [f64; 2]| (p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2);
    snap.instances.iter().filter(|i| i.parent.is_none()).min_by(|a, b| d2(a.pos).total_cmp(&d2(b.pos))).map(|i| i.region)
}
