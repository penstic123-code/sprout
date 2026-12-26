//! 白板上的镜头和跳转：搜索跳到一张卡、飞到区域和位置栏（camera.rs 管飞和单独打开的板）、聚焦开关、
//! 聊天栏点预览时聚焦一块区域（放大不超过 [view] reading，和搜索跳转同一条）、Ctrl+L 整理当前空间；外加"当前视口所在的区域"这条规则（只在要用时算）。

use kb_domain::{Id, Snapshot};

use crate::{board_page::BoardPage, camera::Shot, ops::Request, page::Cx, stage::Stage};

/// 返回栈最大深度（design/map.md 第 5 节）。
pub const BACK_LIMIT: usize = 32;

/// 镜头返回栈：搜索跳转、卡面链接跳转、边缘去处签跳转前压入当前 `Shot`（含地图 id）；
/// 点击位置栏「← 返回」或按 Alt+Left 弹栈飞回；手动平移 / 缩放不清栈。
#[derive(Default, Debug)]
pub struct BackStack {
    shots: Vec<Shot>,
}

impl BackStack {
    pub fn push(&mut self, shot: Shot) {
        if self.shots.len() >= BACK_LIMIT {
            self.shots.remove(0);
        }
        self.shots.push(shot);
    }

    pub fn pop(&mut self) -> Option<Shot> {
        self.shots.pop()
    }

    pub fn is_empty(&self) -> bool {
        self.shots.is_empty()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.shots.len()
    }
}

/// 传送门双击传送的路由决策（纯函数，方便单元测试）：区域走 `Frame`，实例卡走 `Instance`，节点卡走 `Node`，根区域走 `Region`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeleportRoute {
    Frame(Id),
    Instance(Id),
    Node(Id),
    Region(Id),
}

/// 解析传送门目标 `to` 该怎么飞：废纸篓或找不到的目标返回 `None`。
pub fn teleport_route(snap: &Snapshot, to: Id) -> Option<TeleportRoute> {
    if let Some(inst) = snap.instance(to) {
        let node = snap.nodes.get(&inst.node)?;
        if matches!(node.status, kb_domain::Status::Trashed { .. }) {
            return None;
        }
        return Some(if kb_domain::board::is_frame(snap, inst) { TeleportRoute::Frame(to) } else { TeleportRoute::Instance(to) });
    }
    if let Some(node) = snap.nodes.get(&to) {
        if matches!(node.status, kb_domain::Status::Trashed { .. }) {
            return None;
        }
        if let Some(frame) = crate::search::area_frame(snap, to) {
            return Some(TeleportRoute::Frame(frame));
        }
        return Some(TeleportRoute::Node(to));
    }
    if snap.regions.contains_key(&to) {
        return Some(TeleportRoute::Region(to));
    }
    None
}



impl BoardPage {
    /// 把当前所在地图（主地图或独立地图）的镜头写入内存缓存与 `map_state` 表。
    pub fn save_map_view(&mut self, cx: &Cx) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref() else { return };
        let here = l.stage.camera.here();
        if let Some(h) = here
            && !cx.snap.instance(h).is_some_and(|i| kb_domain::board::is_map(cx.snap, i))
        {
            return;
        }
        let key = kb_domain::board::map_key(here);
        let center = crate::camera::Camera::center_of(&l.stage.view, area);
        let ord = self.map_ord.get(&key).copied().unwrap_or_else(|| if here.is_none() { 0 } else { self.map_ord.len() as i64 + 1 });
        let mv = kb_domain::MapView {
            map: key.clone(),
            x: center[0],
            y: center[1],
            zoom: l.stage.view.zoom,
            at: kb_command::clock::now(),
            ord,
        };
        self.map_ord.insert(key.clone(), ord);
        self.map_views.insert(key, mv.clone());
        cx.out.tell(Request::SetMapView(mv));
    }

    /// 切换地图的唯一入口（镜头换空间）：看不见的东西不能留着，否则删除键会删掉另一张地图上的卡。
    fn enter_map(&mut self, cx: &mut Cx, target: Option<Id>) {
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.switch_map(target);
        self.map_changed();
    }

    /// 地图换了（任何路径）：选中、菜单、去处签、画到一半的墨迹都属于旧地图，一处清掉。
    fn map_changed(&mut self) {
        self.gesture.sel.clear();
        self.menu.close();
        self.edge_tags.close();
        self.sketch.live = None;
    }

    /// 切换到另一张地图（`None` = 主地图，`Some(id)` = 独立地图框实例）：
    /// 离开前保存当前地图镜头到 `map_state`，切入后还原目标地图镜头（首次打开自动全览），直接切换不做换层动画。
    pub fn switch_map(&mut self, cx: &mut Cx, target: Option<Id>) {
        let cur = cx.live.as_deref().and_then(|l| l.stage.camera.here());
        if cur == target {
            return;
        }
        if let Some(id) = target
            && !cx.snap.instance(id).is_some_and(|i| kb_domain::board::is_map(cx.snap, i))
        {
            return;
        }
        self.save_map_view(cx);
        let area = self.board_area(cx);
        let key = kb_domain::board::map_key(target);
        let saved = self.map_views.get(&key).cloned();
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.switch_map(target);
        self.map_changed();
        if let Some(mv) = saved {
            l.stage.camera.look_at(&mut l.stage.view, mv.zoom, [mv.x, mv.y], area, cx.theme);
            let updated = kb_domain::MapView { at: kb_command::clock::now(), ..mv };
            self.map_views.insert(key, updated.clone());
            cx.out.tell(Request::SetMapView(updated));
        } else if let Some(c) = l.stage.board.drawn() {
            l.stage.camera.fit_all_instant(&mut l.stage.view, c, area, cx.theme);
            let center = crate::camera::Camera::center_of(&l.stage.view, area);
            let ord = self.map_ord.get(&key).copied().unwrap_or_else(|| if target.is_none() { 0 } else { self.map_ord.len() as i64 + 1 });
            let mv = kb_domain::MapView {
                map: key.clone(),
                x: center[0],
                y: center[1],
                zoom: l.stage.view.zoom,
                at: kb_command::clock::now(),
                ord,
            };
            self.map_ord.insert(key, ord);
            self.map_views.insert(mv.map.clone(), mv.clone());
            cx.out.tell(Request::SetMapView(mv));
        }
        l.window.request_redraw();
    }

    /// 传送门双击传送：压返回栈，按目标类型平滑飞向目标（独立地图直接切换，区域 `fit`，卡片 `jump`，根区域 `fit_region`）。
    pub fn teleport(&mut self, cx: &mut Cx, to: Id) {
        let Some(route) = teleport_route(cx.snap, to) else { return };
        match route {
            TeleportRoute::Frame(frame) => self.jump_area(cx, frame),
            TeleportRoute::Instance(inst) => self.jump_to_inst(cx, inst),
            TeleportRoute::Node(node) => self.jump(cx, node),
            TeleportRoute::Region(region) => {
                self.push_back(cx);
                if cx.live.as_deref().and_then(|l| l.stage.camera.here()).is_some() {
                    self.save_map_view(cx);
                    self.enter_map(cx, None);
                }
                let area = self.board_area(cx);
                let Some(l) = cx.live.as_deref_mut() else { return };
                let now = l.start.elapsed().as_secs_f64();
                let Some(c) = l.stage.board.drawn() else { return };
                l.stage.camera.fit_region(region, &l.stage.view, c, area, now, cx.theme);
                l.window.request_redraw();
            }
        }
    }

    /// 跳转前将当前镜头压入返回栈。
    pub fn push_back(&mut self, cx: &Cx) {
        let Some(l) = cx.live.as_deref() else { return };
        self.back.push(l.stage.camera.save(&l.stage.view));
    }

    /// 弹栈并平滑飞回上一个镜头（跨地图则先存当前地图镜头再切回原地图）。
    pub fn go_back(&mut self, cx: &mut Cx) -> bool {
        let Some(shot) = self.back.pop() else { return false };
        let cur = cx.live.as_deref().and_then(|l| l.stage.camera.here());
        if shot.map() != cur {
            self.save_map_view(cx);
        }
        let Some(l) = cx.live.as_deref_mut() else { return false };
        let now = l.start.elapsed().as_secs_f64();
        l.stage.camera.fly_shot(&shot, &mut l.stage.view, cx.snap, now, cx.theme);
        l.window.request_redraw();
        if shot.map() != cur {
            self.map_changed();
        }
        true
    }

    /// 飞到区域或独立地图（搜索选中区域、传送门、卡面链接或去处签指向区域）：先压返回栈，跨地图时自动切换再定位。
    pub fn jump_area(&mut self, cx: &mut Cx, frame: Id) {
        self.push_back(cx);
        let cur = cx.live.as_deref().and_then(|l| l.stage.camera.here());
        let inst = cx.snap.instance(frame);
        let target_map = inst.and_then(|i| kb_domain::board::map_of(cx.snap, i));
        // 目标本身就是一张独立地图：直接切换地图（还原其记忆镜头或首次全览）。
        if target_map == Some(frame) && inst.is_some_and(|i| i.parent.is_none()) {
            self.switch_map(cx, Some(frame));
            return;
        }
        if target_map != cur {
            self.save_map_view(cx);
            if target_map.is_some() {
                self.open_frame(cx, frame);
                return;
            }
            self.enter_map(cx, None);
            self.fit(cx, frame);
            return;
        }
        if crate::camera::sheet_of(cx.snap, frame) != cur {
            self.open_frame(cx, frame);
        } else {
            self.fit(cx, frame);
        }
    }

    /// 飞向目标节点的唯一入口（卡面链接、搜索、聊天链接、去处签、目录"在白板上看"）：目标为区域走 `jump_area`；
    /// 为卡片时优先取当前地图上的实例，跨地图时先保存当前地图镜头再切过去并放大到能看清卡片。
    /// 返回栈只在真的飞了才压（`jump_instance` / `jump_area` 里）；卡只在收集盒里、白板上没有实例时打开卡本身，不压栈。
    pub fn jump(&mut self, cx: &mut Cx, node: Id) {
        if let Some(frame) = crate::search::area_frame(cx.snap, node) {
            self.jump_area(cx, frame);
            return;
        }
        // 按白板正在画的那份快照找（路径要和画出来的空间一致；包含独立地图里的实例，排除收集盒架子单卡）。
        let (cur_map, target) = {
            let Some(l) = cx.live.as_deref() else { return };
            let cur = l.stage.camera.here();
            let Some(c) = l.stage.board.drawn() else { return };
            let picked = kb_domain::board::placed(&c.snap, node)
                .find(|i| kb_domain::board::map_of(&c.snap, i) == cur)
                .or_else(|| kb_domain::board::placed(&c.snap, node).next());
            let Some(i) = picked else {
                self.float_windows.open_note(node, crate::page_doc::Origin::Inbox);
                return;
            };
            (cur, (i.id, kb_domain::board::map_of(&c.snap, i)))
        };
        if target.1 != cur_map {
            self.save_map_view(cx);
        }
        self.jump_instance(cx, target.0);
    }

    /// 跳到指定实例，跨地图时先保存当前地图镜头再切过去（目录视图"在白板上看"）。
    pub fn jump_to_inst(&mut self, cx: &mut Cx, inst: Id) {
        let cross = cx.live.as_deref().is_some_and(|l| {
            let cur = l.stage.camera.here();
            l.stage.board.drawn().and_then(|c| c.snap.instance(inst).map(|i| kb_domain::board::map_of(&c.snap, i) != cur)).unwrap_or(false)
        });
        if cross {
            self.save_map_view(cx);
        }
        self.jump_instance(cx, inst);
    }

    /// 同 `jump`，指定跳到哪一个实例（拖进来的笔记本来就在这块白板上时用）。压返回栈在这里（所有飞到卡的路都经过）。
    pub fn jump_instance(&mut self, cx: &mut Cx, inst: Id) {
        self.push_back(cx);
        let reading = cx.theme.view.reading;
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        let s = &mut l.stage;
        let Some(c) = s.board.drawn() else { return };
        self.gesture.sel.set([inst]);
        let zoom = s.view.zoom.max(reading);
        s.camera.jump_to(inst, zoom, area, &mut s.view, c, now, cx.theme);
        self.search.close();
        l.window.request_redraw();
    }

    /// 打开一块板（框实例 frame）：在地图上的飞过去；演示板和收集盒里的板单独打开，
    /// 镜头让板里的卡占露出来的白板的 `[ai_demo] fill`（design/ai-demo.md「镜头跟随」）。
    pub fn open_frame(&mut self, cx: &mut Cx, frame: Id) {
        let (fill, area) = (cx.theme.ai_demo.fill as f64, self.board_area(cx));
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        let s = &mut l.stage;
        let Some(c) = s.board.drawn() else { return };
        s.camera.open(frame, fill, area, &mut s.view, c, now, cx.theme);
        self.gesture.sel.clear();
        l.window.request_redraw();
    }

    /// 点区域名、双击区域空地：飞过去把它装下。
    pub fn fit(&mut self, cx: &mut Cx, frame: Id) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        l.stage.fit(frame, area, now, cx.theme);
        l.window.request_redraw();
    }

    /// Esc、点"首页"：关掉单独打开的板，回到打开前的地图镜头。本来就在地图上返回 false。
    pub fn close_sheet(&mut self, cx: &mut Cx) -> bool {
        let Some(l) = cx.live.as_deref_mut() else { return false };
        let closed = l.stage.camera.close(&mut l.stage.view);
        if closed {
            self.gesture.sel.clear();
            l.window.request_redraw();
        }
        closed
    }

    /// 打开聊天演示条上的那块板（步骤块的 board）：框走 `open_frame`，根空间的白板聚焦那块区域。返回它落在哪个空间。
    pub fn open_board(&mut self, cx: &mut Cx, board: Id) -> Option<kb_domain::board::Space> {
        let (space, _) = kb_domain::board::space(cx.snap, board)?;
        let here = cx.live.as_deref().and_then(|l| l.stage.camera.here());
        match space {
            kb_domain::board::Space::Frame { frame, .. } if here != Some(frame) => self.open_frame(cx, frame),
            kb_domain::board::Space::Root(region) if self.board_now(cx) != Some(region) => self.focus_region(cx, region),
            _ => {}
        }
        Some(space)
    }

    /// 阅读页白板切换器选定了新工作白板：保持左右分屏，并把右侧白板直接对到目标白板。
    pub fn switch_read_board(&mut self, cx: &mut Cx, choice: crate::board_picker::Choice) {
        let Some((book_id, book_title, _)) = self.overlays.read.reading_book().map(|(id, t, b)| (id, t.to_string(), b)) else { return };
        self.overlays.read.set_full(false);
        match choice {
            crate::board_picker::Choice::Book => {
                self.overlays.read.set_board_target(crate::read_page::BoardTarget::Book);
                if let Some(sp) = crate::read_page::book_space(cx.snap, &cx.cmd.space.default_board, book_id, &book_title) {
                    self.apply(cx, crate::overlays::Effect::PanBoard(sp));
                } else {
                    self.enter_map(cx, None);
                }
            }
            crate::board_picker::Choice::Main | crate::board_picker::Choice::NewDemo => {
                self.overlays.read.set_board_target(crate::read_page::BoardTarget::Main);
                if let Some(sp) = kb_command::main_board(cx.snap, cx.cmd) {
                    self.apply(cx, crate::overlays::Effect::PanBoard(sp));
                } else {
                    self.enter_map(cx, None);
                }
            }
            crate::board_picker::Choice::Board { id, name } => {
                self.overlays.read.set_board_target(crate::read_page::BoardTarget::Board { id, name });
                if let Some((sp, _)) = kb_domain::board::space(cx.snap, id) {
                    self.apply(cx, crate::overlays::Effect::PanBoard(sp));
                }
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
        let insts: Vec<Id> = cx.snap.instances.iter().filter(|i| cards.contains(&i.node) && i.region == space.region() && i.parent == space.parent()).map(|i| i.id).collect();
        let Some(c) = l.stage.board.drawn() else { return };
        // 卡的位置存在它自己那个框里，换到当前空间（地图或开着的那块板）里取中心。
        let at: Vec<[f64; 2]> = insts.iter().filter_map(|i| c.spaces.at.get(i)).map(|&k| crate::camera::placed(c, k, l.stage.camera.here()).0).collect();
        if at.is_empty() {
            return;
        }
        let n = at.len() as f64;
        let center = at.iter().fold([0.0; 2], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n]);
        let now = l.start.elapsed().as_secs_f64();
        let zoom = l.stage.camera.goal_zoom(&l.stage.view);
        l.stage.camera.fly_to(&l.stage.view, center, zoom, area, now, cx.theme);
        self.ai_motion.drop(insts.into_iter(), zoom, cx.theme);
        l.window.request_redraw();
    }

    /// 用户眼前这块白板（`board_here`）。
    fn board_now(&self, cx: &Cx) -> Option<Id> {
        let l = cx.live.as_deref()?;
        board_here(cx.snap, &l.stage, self.board_area(cx)[0])
    }

    /// 点位置栏里的区域名（主地图上的顶层 Region）：平滑飞过去装下它。
    pub fn fit_region_crumb(&mut self, cx: &mut Cx, region: Id) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        let now = l.start.elapsed().as_secs_f64();
        let Some(c) = l.stage.board.drawn() else { return };
        l.stage.camera.fit_region(region, &l.stage.view, c, area, now, cx.theme);
        l.window.request_redraw();
    }

    /// 聚焦按钮 / F 键：没在聚焦就聚焦选中的那一张，在聚焦就退出。
    pub fn toggle_focus(&mut self, cx: &mut Cx) {
        let h = Self::here(cx);
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.cancel();
        if self.spot.active() {
            self.spot.exit();
        } else if let [inst] = self.gesture.sel.cards().iter().copied().collect::<Vec<_>>()[..] {
            self.spot.enter(inst, cx.snap, cx.theme, h);
        }
    }

    /// Ctrl+L：选中了卡就整理装着它的那个框（没装在框里就是它那块区域）；没选就整理眼前这块（位置栏最里面那个框，
    /// 不在框里是视野中心的区域）。选中的卡钉住不动。聚焦中不整理：它从不改动保存的位置，看不见的卡被挪走也说不清。
    pub fn arrange(&mut self, cx: &mut Cx) {
        let side = self.board_area(cx)[0];
        let Some(l) = cx.live.as_deref() else { return };
        if self.spot.active() {
            return;
        }
        let picked = self.gesture.sel.cards().iter().copied().min().and_then(|i| cx.snap.instance(i));
        let target = match picked {
            Some(i) => Some((i.parent, i.region)),
            None => match self.place.last().and_then(|&f| cx.snap.instance(f)) {
                Some(frame) => Some((Some(frame.id), frame.region)),
                None => board_here(cx.snap, &l.stage, side).and_then(|b| kb_domain::board::space(cx.snap, b)).map(|(s, _)| (s.parent(), s.region())),
            },
        };
        let Some((space, region)) = target else { return };
        let pinned: Vec<Id> = self.gesture.sel.cards().iter().copied().collect();
        cx.out.send(Request::Arrange { space, region, pinned, spacing: cx.theme.layout.spacing });
    }

    /// 白板聚焦到一块区域：先回根空间（区域按世界坐标取景），再整块放进聊天栏右边露出来的地方。
    pub fn focus_region(&mut self, cx: &mut Cx, region: Id) {
        self.push_back(cx);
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

/// 用户眼前这块白板（design/ai-demo.md「目标白板」），一处算：开着的单独的板（独立地图、单张，`camera.here`）就是它，
/// 否则是露出来的白板（聊天栏 side 右边）中心落在的区域。返回白板地址（kb-domain `board::space` 认）：聊天的当前白板、
/// 外部工具的 here、写板命令没给白板时的落点（kb-command `Cx::here`）、整理眼前这块都用它。只在要用时算，不每帧算。
pub fn board_here(snap: &Snapshot, stage: &Stage, side: f64) -> Option<Id> {
    let v = &stage.view;
    stage.camera.here().or_else(|| snap.region_at(None, v.to_world([(side + v.size[0]) / 2.0, v.size[1] / 2.0])))
}

#[cfg(test)]
mod tests {
    use kb_scene::Viewport;

    use super::{BACK_LIMIT, BackStack};
    use crate::camera::Camera;

    /// M2 返回栈：压弹顺序正确、超过上限 32 丢弃最老记录、保留地图 id。
    #[test]
    fn back_stack_push_pop_and_limit() {
        let mut stack = BackStack::default();
        assert!(stack.is_empty());
        let cam = Camera::default();
        for i in 0..(BACK_LIMIT + 5) {
            let v = Viewport { pan: [i as f64, 0.0], zoom: 1.0, dpr: 1.0, size: [1000.0, 800.0] };
            stack.push(cam.save(&v));
        }
        assert_eq!(stack.len(), BACK_LIMIT);
        let top = stack.pop().expect("栈非空");
        assert_eq!(top.map(), None);
        assert_eq!(stack.len(), BACK_LIMIT - 1);
        for _ in 0..(BACK_LIMIT - 1) {
            assert!(stack.pop().is_some());
        }
        assert!(stack.is_empty());
        assert!(stack.pop().is_none());
    }

    /// M4 传送门双击路由：区域走 Frame，卡实例走 Instance，卡节点走 Node，区域走 Region，废纸篓与缺失目标返回 None。
    #[test]
    fn portal_teleport_route_resolution() {
        use kb_domain::{Id, Instance, Node, Region, Snapshot, Status};
        use super::{TeleportRoute, teleport_route};

        let mut snap = Snapshot::default();
        let reg = Region { id: Id(1), name: "main".into(), bounds: [0.0, 0.0, 100.0, 100.0], style: None, page: None };
        snap.regions.insert(reg.id, reg);
        snap.nodes.insert(Id(2), Node { id: Id(2), kind: "group".into(), status: Status::Confirmed, title: "区域".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(3), node: Id(2), region: Id(1), parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None });
        snap.nodes.insert(Id(4), Node { id: Id(4), kind: "note".into(), status: Status::Confirmed, title: "卡片".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(5), node: Id(4), region: Id(1), parent: None, pos: [10.0, 10.0], size: None, style: None, pad: None, z: None });
        snap.nodes.insert(Id(6), Node { id: Id(6), kind: "note".into(), status: Status::Trashed { at: 0 }, title: "已删".into(), body: String::new(), aliases: vec![] });

        assert_eq!(teleport_route(&snap, Id(3)), Some(TeleportRoute::Frame(Id(3))));
        assert_eq!(teleport_route(&snap, Id(5)), Some(TeleportRoute::Instance(Id(5))));
        assert_eq!(teleport_route(&snap, Id(4)), Some(TeleportRoute::Node(Id(4))));
        assert_eq!(teleport_route(&snap, Id(1)), Some(TeleportRoute::Region(Id(1))));
        assert_eq!(teleport_route(&snap, Id(6)), None);
        assert_eq!(teleport_route(&snap, Id(999)), None);
    }

    /// 换地图（四条路径都经 `map_changed`）：选中清空，否则删除键会删掉另一张地图上看不见的卡。
    #[test]
    fn changing_map_drops_the_selection() {
        use kb_domain::Id;
        let mut page = crate::board_page::BoardPage::new(crate::read_page::ReadPage::new(crate::books::Books::start(crate::books::start_reader()).reading(|| {})));
        page.gesture.sel.set([Id(1), Id(2)]);
        page.map_changed();
        assert!(page.gesture.sel.is_empty());
    }

    #[test]
    fn switch_read_board_unifies_all_choices_in_split_without_float_windows() {
        use std::sync::Arc;
        use kb_domain::{Id, Instance, Node, Region, Snapshot, Status, board, demo, shelf};
        use crate::{board_picker::Choice, chat::ChatPane, page::{Cx, Nav, Outbox}, read_page::BoardTarget};

        let mut snap = Snapshot::default();
        snap.regions.insert(Id(1), Region { id: Id(1), name: "main".into(), bounds: [0.0; 4], style: None, page: None });
        snap.regions.insert(shelf::ID, shelf::region());
        snap.nodes.insert(Id(10), Node { id: Id(10), kind: "note".into(), status: Status::Confirmed, title: "置身事内".into(), body: "[书](../files/b.pdf)\n".into(), aliases: vec![] });
        snap.nodes.insert(Id(11), Node { id: Id(11), kind: board::KIND.into(), status: Status::Draft, title: "置身事内".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(110), node: Id(11), region: shelf::ID, parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None });
        snap.nodes.insert(Id(20), Node { id: Id(20), kind: demo::KIND.into(), status: Status::Confirmed, title: "演示板".into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: Id(200), node: Id(20), region: Id(1), parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None });
        let snap = Arc::new(snap);

        let theme = kb_theme::load(&[]).expect("内置主题");
        let cmd = Arc::new(crate::vault::default_settings());
        let mut out = Outbox::new(None);
        let mut chat = ChatPane::default();
        let mut nav = Nav::new();
        let mut cx = Cx { snap: &snap, theme: &theme, space: crate::vault::space(&cmd), cmd: &cmd, out: &mut out, chat: &mut chat, live: None, nav: &mut nav, open: None };

        let mut page = crate::board_page::BoardPage::new(crate::read_page::ReadPage::new(crate::books::Books::start(crate::books::start_reader()).reading(|| {})));
        page.overlays.read.open_book(&snap, Id(10));

        for (choice, expected) in [
            (Choice::Book, BoardTarget::Book),
            (Choice::Main, BoardTarget::Main),
            (Choice::Board { id: Id(200), name: "演示板".into() }, BoardTarget::Board { id: Id(200), name: "演示板".into() }),
            (Choice::NewDemo, BoardTarget::Main),
        ] {
            page.overlays.read.set_full(true);
            page.switch_read_board(&mut cx, choice);
            assert!(!page.float_windows.is_open());
            assert!(page.overlays.read.half());
            let (_, _, target) = page.overlays.read.reading_book().expect("还在读书");
            assert!(target == expected);
        }
    }
}
