//! 白板上的镜头和跳转：搜索跳到一张卡、Esc、飞进 / 飞出框（camera.rs 管路径和换坐标系）、聚焦开关、
//! 聊天栏点预览时聚焦一块区域（放大不超过 [view] reading，和搜索跳转同一条）、Ctrl+L 整理当前空间；外加"当前视口所在的区域"这条规则（只在要用时算）。

use kb_domain::{Id, Snapshot};

use crate::{board_page::BoardPage, ops::Request, page::Cx, stage::Stage};

impl BoardPage {
    /// 搜索 / 卡片关联跳转：选中它的卡，相机平滑飞过去并放大到能看清卡片（落在聊天栏右侧露出来的白板正中）。
    pub fn jump(&mut self, cx: &mut Cx, node: Id) {
        // 按白板正在画的那份快照找（路径要和画出来的空间一致）。
        let drawn = cx.live.as_deref().and_then(|l| l.stage.board.drawn());
        if let Some(inst) = drawn.and_then(|c| c.snap.instances.iter().find(|i| i.node == node)).map(|i| i.id) {
            self.jump_instance(cx, inst);
        }
    }

    /// 同 `jump`，指定跳到哪一个实例（拖进来的笔记本来就在这块白板上时用）。
    pub fn jump_instance(&mut self, cx: &mut Cx, inst: Id) {
        let reading = cx.theme.view.reading;
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        let s = &mut l.stage;
        let Some(c) = s.board.drawn() else { return };
        self.gesture.selected_edge = None;
        self.gesture.selected = [inst].into();
        let zoom = s.view.zoom.max(reading);
        s.camera.jump_to(inst, zoom, area, &mut s.view, c, None, now, cx.theme);
        self.search.close();
        l.window.request_redraw();
    }

    /// 打开一块演示板（框实例 frame）：路径设成进到它里面，镜头让板里的卡占露出来的白板的 `[ai_demo] fill`（design/ai-demo.md「镜头跟随」）。
    pub fn open_demo(&mut self, cx: &mut Cx, frame: Id) {
        let (fill, area) = (cx.theme.ai_demo.fill as f64, self.board_area(cx));
        let Some(l) = cx.live.as_deref_mut() else { return };
        let s = &mut l.stage;
        let Some(c) = s.board.drawn() else { return };
        s.camera.open(frame, fill, area, &mut s.view, c);
        self.gesture.selected_edge = None;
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

    /// 打开聊天栏星芒片当前指向的目标白板：
    /// 收集盒里的独立演示板（Session / NewDemo / ai_demo 板）→ 弹出独立白板窗；
    /// 主白板或主白板上的子白板 → 关闭弹窗，直接在主白板打开 / 跳转。
    pub fn open_target(&mut self, cx: &mut Cx, target: kb_ai::Target) {
        if crate::demo_popup::is_standalone(cx.snap, target) {
            let board = match target {
                kb_ai::Target::Board(id) => Some(id),
                kb_ai::Target::NewDemo => None,
                kb_ai::Target::Session => cx.chat.session_demo_board(cx.snap).or_else(|| crate::demo_popup::latest_demo(cx.snap)),
                kb_ai::Target::Main => None,
            };
            self.demo_popup.open(board);
            return;
        }
        self.demo_popup.close();
        match target {
            kb_ai::Target::Main => {
                if cx.live.as_deref().is_some_and(|l| !l.stage.camera.path().is_empty()) {
                    self.fly_out(cx, 0);
                }
            }
            kb_ai::Target::Board(id) => _ = self.open_board(cx, id),
            _ => {}
        }
    }

    /// 阅读页白板切换器选定了新工作白板：
    /// - 选「本书专属白板」或收集盒里的独立演示板 → 用可缩放独立白板弹窗打开；
    /// - 选「主白板」或主白板上的任意子白板 → 关闭弹窗，切到分屏并把右侧主白板对到目标白板。
    pub fn switch_read_board(&mut self, cx: &mut Cx, choice: crate::board_picker::Choice) {
        let Some((book_title, _)) = self.overlays.read.reading_target().map(|(t, b)| (t.to_string(), b)) else { return };
        match choice {
            crate::board_picker::Choice::Book => {
                self.overlays.read.set_board_target(crate::read_page::BoardTarget::Book);
                let reg = cx.snap.region_named(&book_title).map(|r| r.id);
                self.demo_popup.open_book_board(book_title, reg);
            }
            crate::board_picker::Choice::Main => {
                self.overlays.read.set_board_target(crate::read_page::BoardTarget::Main);
                self.overlays.read.set_full(false);
                self.demo_popup.close();
                if let Some(reg) = cx.snap.region_named("main") {
                    self.apply(cx, crate::overlays::Effect::PanBoard(kb_domain::board::Space::Root(reg.id)));
                }
            }
            crate::board_picker::Choice::Board { id, name } => {
                self.overlays.read.set_board_target(crate::read_page::BoardTarget::Board { id, name: name.clone() });
                if crate::demo_popup::is_demo_board(cx.snap, id) {
                    self.demo_popup.open_book_board(name, Some(id));
                } else {
                    self.overlays.read.set_full(false);
                    self.demo_popup.close();
                    if let Some((sp, _)) = kb_domain::board::space(cx.snap, id) {
                        self.apply(cx, crate::overlays::Effect::PanBoard(sp));
                    }
                }
            }
            crate::board_picker::Choice::NewDemo => {
                self.demo_popup.open(None);
            }
        }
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

    /// Esc（盖层页开着时键盘不到这里，交给那一页的 `Overlay::back`）：编辑页开着就关上它（从聚焦看展开的就回到聚焦看）；聚焦看分层退（浮窗 → 退出绘制 → 飞回原位）；工具条弹窗先收起；托盘开着就收起；聚焦返回上一层；手绘/放置工具退回选取；连线中取消连线；右键菜单开着就收起、浮条展开着就回一级；
    /// 还有选中的就清掉选中；都没有才飞出一层框。
    pub fn escape(&mut self, cx: &mut Cx) {
        // 编辑页开着时 Esc 先关它，再是演示白板弹窗、聚焦看（分层退）、播放（在子框里先退出这一层）。
        if self.read_board_picker.is_open() {
            self.read_board_picker.close();
        } else if self.page.close() || self.demo_popup.esc() || self.focus.escape() || self.play_view.escape() {
        } else if self.toolbar.has_popup() {
            self.toolbar.dismiss();
        } else if self.tray.close() {
        } else if self.spot.active() {
            let h = Self::here(cx);
            self.spot.back(cx.snap, cx.theme, h);
        } else if self.sketch.tool != kb_scene::ui::InkTool::Select {
            // 拿着画笔 / 橡皮擦 / 套索 / 贴纸 / 卡片 / 文字 / 白板工具：放下，回到选取。
            self.sketch.tool = kb_scene::ui::InkTool::Select;
            self.sketch.live = None;
            self.toolbar.dismiss();
        } else if self.linking.take().is_some() || self.menu.close() || self.float.back() {
        } else if !self.gesture.selected.is_empty() || self.gesture.selected_edge.is_some() {
            self.gesture.selected_edge = None;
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

    /// 点左上角面包屑跳到第 `level` 层（0 = 根空间概览，> 0 = `crumb_path[level - 1]` 对应的白板）。
    /// 若目标在当前相机路径外层则退回对应子空间，否则在当前空间内平滑把镜头飞到该白板合适视野。
    pub fn crumb_go(&mut self, cx: &mut Cx, level: usize, crumb_path: &[Id]) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let cam_depth = l.stage.camera.path().len();
        if level < cam_depth {
            let now = l.start.elapsed().as_secs_f64();
            l.stage.fly_out(level, area, self.shown(l.stage.camera.here()), now, cx.theme);
            l.window.request_redraw();
            return;
        }
        let now = l.start.elapsed().as_secs_f64();
        let Some(c) = l.stage.board.drawn() else { return };
        let (snap, sp) = (&*c.snap, &c.spaces);
        let cur = l.stage.camera.here().and_then(|f| sp.at.get(&f)).and_then(|&k| sp.items[k].frame).unwrap_or(0);
        if level == 0 {
            if let Some(k) = crumb_path.first().and_then(|f| sp.at.get(f).copied()) {
                let pos = sp.pos_in(snap, k, cur);
                let size = sp.items[k].size.map(|v| v * sp.scale_of(sp.items[k].space) / sp.scale_of(cur));
                let ratio = (size[0] * l.stage.view.dpr / l.stage.view.size[0]).max(size[1] * l.stage.view.dpr / l.stage.view.size[1]).max(1e-6);
                let zoom = (cx.theme.frame.exit as f64 / ratio).clamp(cx.theme.view.zoom_min, cx.theme.view.zoom_max);
                l.stage.camera.fly_to(&l.stage.view, pos, zoom, area, now, cx.theme);
            } else {
                l.stage.camera.fly_to(&l.stage.view, crate::focus::home(snap), cx.theme.view.zoom_start, area, now, cx.theme);
            }
        } else if let Some(k) = crumb_path.get(level - 1).and_then(|f| sp.at.get(f).copied()) {
            let center = sp.pos_in(snap, k, cur);
            let size = sp.items[k].size.map(|v| v * sp.scale_of(sp.items[k].space) / sp.scale_of(cur));
            let ([top, bottom, side], d) = (cx.theme.camera.fill, l.stage.view.dpr);
            let inner = [area[0] + side * d, area[1] + top * d, area[2] - side * d, area[3] - bottom * d];
            let fit = (((inner[2] - inner[0]) / size[0].max(1.0)).min((inner[3] - inner[1]) / size[1].max(1.0)) / d).clamp(cx.theme.view.zoom_min, cx.theme.view.zoom_max);
            l.stage.camera.fly_to(&l.stage.view, center, fit, inner, now, cx.theme);
        }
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
        if self.spot.active() {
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
