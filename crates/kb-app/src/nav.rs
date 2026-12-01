//! 白板上的镜头和跳转：搜索跳到一张卡、Esc、飞到区域和位置栏（camera.rs 管飞和单独打开的板）、聚焦开关、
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
        let is_frame = kb_domain::board::is_board(node) || snap.instances.iter().any(|c| c.parent == Some(to));
        return Some(if is_frame { TeleportRoute::Frame(to) } else { TeleportRoute::Instance(to) });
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

/// 地图在 `map_state` 表里的键：主地图为 `"main"`，独立地图为框实例 id 字符串。
pub fn map_key(map: Option<Id>) -> String {
    map.map_or_else(|| "main".to_string(), |id| id.to_string())
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64)
}

impl BoardPage {
    /// 把当前所在地图（主地图或独立地图）的镜头写入内存缓存与 `map_state` 表。
    pub fn save_map_view(&mut self, cx: &Cx) {
        let area = self.board_area(cx);
        let Some(l) = cx.live.as_deref() else { return };
        let here = l.stage.camera.here();
        if let Some(h) = here
            && !cx.snap.instance(h).is_some_and(|i| kb_domain::board::map_of(cx.snap, i) == Some(h))
        {
            return;
        }
        let key = map_key(here);
        let center = crate::camera::Camera::center_of(&l.stage.view, area);
        let ord = self.map_ord.get(&key).copied().unwrap_or_else(|| if here.is_none() { 0 } else { self.map_ord.len() as i64 + 1 });
        let mv = kb_domain::MapView {
            map: key.clone(),
            x: center[0],
            y: center[1],
            zoom: l.stage.view.zoom,
            at: unix_now(),
            ord,
        };
        self.map_ord.insert(key.clone(), ord);
        self.map_views.insert(key, mv.clone());
        cx.out.tell(Request::SetMapView(mv));
    }

    /// 切换到另一张地图（`None` = 主地图，`Some(id)` = 独立地图框实例）：
    /// 离开前保存当前地图镜头到 `map_state`，切入后还原目标地图镜头（首次打开自动全览），直接切换不做换层动画。
    pub fn switch_map(&mut self, cx: &mut Cx, target: Option<Id>) {
        let cur = cx.live.as_deref().and_then(|l| l.stage.camera.here());
        if cur == target {
            return;
        }
        if let Some(id) = target
            && !cx.snap.instance(id).is_some_and(|i| kb_domain::board::map_of(cx.snap, i) == Some(id))
        {
            return;
        }
        self.save_map_view(cx);
        let area = self.board_area(cx);
        let key = map_key(target);
        let saved = self.map_views.get(&key).cloned();
        let Some(l) = cx.live.as_deref_mut() else { return };
        l.stage.camera.switch_map(target);
        self.gesture.selected_edge = None;
        self.gesture.selected.clear();
        if let Some(mv) = saved {
            l.stage.camera.look_at(&mut l.stage.view, mv.zoom, [mv.x, mv.y], area, cx.theme);
            let updated = kb_domain::MapView { at: unix_now(), ..mv };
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
                at: unix_now(),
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
            TeleportRoute::Instance(inst) => {
                self.push_back(cx);
                let target_map = cx.snap.instance(inst).and_then(|i| kb_domain::board::map_of(cx.snap, i));
                if target_map != cx.live.as_deref().and_then(|l| l.stage.camera.here()) {
                    self.save_map_view(cx);
                }
                self.jump_instance(cx, inst);
            }
            TeleportRoute::Node(node) => {
                self.push_back(cx);
                self.jump(cx, node);
            }
            TeleportRoute::Region(region) => {
                self.push_back(cx);
                if cx.live.as_deref().and_then(|l| l.stage.camera.here()).is_some() {
                    self.save_map_view(cx);
                    if let Some(l) = cx.live.as_deref_mut() {
                        l.stage.camera.switch_map(None);
                    }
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
            if let Some(l) = cx.live.as_deref_mut() {
                l.stage.camera.switch_map(None);
            }
            self.fit(cx, frame);
            return;
        }
        if crate::camera::sheet_of(cx.snap, frame) != cur {
            self.open_frame(cx, frame);
        } else {
            self.fit(cx, frame);
        }
    }

    /// 飞向目标节点（卡面链接、搜索或去处签）：先压返回栈，目标为区域走 `fit`，为卡片走 `jump`。
    pub fn jump_node_with_back(&mut self, cx: &mut Cx, node: Id) {
        if let Some(frame) = crate::search::area_frame(cx.snap, node) {
            self.jump_area(cx, frame);
        } else {
            self.push_back(cx);
            self.jump(cx, node);
        }
    }

    /// 搜索 / 卡片关联跳转：优先取当前地图上的实例，跨地图时先保存当前地图镜头再切过去并放大到能看清卡片。
    pub fn jump(&mut self, cx: &mut Cx, node: Id) {
        // 按白板正在画的那份快照找（路径要和画出来的空间一致；包含独立地图里的实例，排除收集盒架子单卡）。
        let (cur_map, target) = {
            let Some(l) = cx.live.as_deref() else { return };
            let cur = l.stage.camera.here();
            let Some(c) = l.stage.board.drawn() else { return };
            let picked = kb_domain::board::placed(&c.snap, node)
                .find(|i| kb_domain::board::map_of(&c.snap, i) == cur)
                .or_else(|| kb_domain::board::placed(&c.snap, node).next());
            let Some(i) = picked else { return };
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
        self.gesture.selected_edge = None;
        self.gesture.selected.clear();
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
            self.gesture.selected_edge = None;
            self.gesture.selected.clear();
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
            kb_domain::board::Space::Root(region) if here.is_some() || self.region_now(cx) != Some(region) => self.focus_region(cx, region),
            _ => {}
        }
        Some(space)
    }

    /// 打开聊天栏星芒片当前指向的目标白板：
    /// 收集盒里的独立演示板（Session / NewDemo / ai_demo 板）→ 弹出独立白板窗；
    /// 主白板或主白板上的子白板 → 关闭弹窗，直接在主白板打开 / 跳转。
    pub fn open_target(&mut self, cx: &mut Cx, target: kb_ai::Target) {
        if crate::float_window::is_standalone(cx.snap, target) {
            let board = match target {
                kb_ai::Target::Board(id) => Some(id),
                kb_ai::Target::NewDemo => None,
                kb_ai::Target::Session => cx.chat.session_demo_board(cx.snap).or_else(|| crate::float_window::latest_demo(cx.snap)),
                kb_ai::Target::Main => None,
            };
            self.float_windows.open_demo(board);
            return;
        }
        self.float_windows.close_demo();
        match target {
            kb_ai::Target::Main => _ = self.close_sheet(cx),
            kb_ai::Target::Board(id) => _ = self.open_board(cx, id),
            _ => {}
        }
    }

    /// 阅读页白板切换器选定了新工作白板：
    /// - 选「本书专属白板」或收集盒里的独立演示板 → 用浮动小窗打开；
    /// - 选「主白板」或主白板上的任意子白板 → 关闭读书小窗，切到分屏并把右侧主白板对到目标白板。
    pub fn switch_read_board(&mut self, cx: &mut Cx, choice: crate::board_picker::Choice) {
        let Some((book_id, book_title, _)) = self.overlays.read.reading_book().map(|(id, t, b)| (id, t.to_string(), b)) else { return };
        match choice {
            crate::board_picker::Choice::Book => {
                self.overlays.read.set_board_target(crate::read_page::BoardTarget::Book);
                let target = kb_domain::board::book_frame(cx.snap, book_id)
                    .or_else(|| cx.snap.region_named(&book_title).map(|r| r.id));
                self.float_windows.open_book_board(book_title, target);
            }
            crate::board_picker::Choice::Main => {
                self.overlays.read.set_board_target(crate::read_page::BoardTarget::Main);
                self.overlays.read.set_full(false);
                self.float_windows.close_read();
                if let Some(reg) = cx.snap.region_named("main") {
                    self.apply(cx, crate::overlays::Effect::PanBoard(kb_domain::board::Space::Root(reg.id)));
                }
            }
            crate::board_picker::Choice::Board { id, name } => {
                self.overlays.read.set_board_target(crate::read_page::BoardTarget::Board { id, name: name.clone() });
                if crate::float_window::is_demo_board(cx.snap, id) {
                    self.float_windows.open_book_board(name, Some(id));
                } else {
                    self.overlays.read.set_full(false);
                    self.float_windows.close_read();
                    if let Some((sp, _)) = kb_domain::board::space(cx.snap, id) {
                        self.apply(cx, crate::overlays::Effect::PanBoard(sp));
                    }
                }
            }
            crate::board_picker::Choice::NewDemo => {
                self.float_windows.open_demo(None);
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

    /// 露出来的白板中心落在的区域（根空间）。
    fn region_now(&self, cx: &Cx) -> Option<Id> {
        let l = cx.live.as_deref()?;
        region_here(cx.snap, &l.stage, self.board_area(cx)[0])
    }

    /// Esc（盖层页开着时键盘不到这里，交给那一页的 `Overlay::back`）：编辑页开着就关上它（从聚焦看展开的就回到聚焦看）；聚焦看分层退（浮窗 → 退出绘制 → 飞回原位）；工具条弹窗先收起；托盘开着就收起；聚焦返回上一层；手绘/放置工具退回选取；连线中取消连线；右键菜单开着就收起、浮条展开着就回一级；
    /// 还有选中的就清掉选中；都没有、而且开着一块单独的板，才关掉它回地图。
    pub fn escape(&mut self, cx: &mut Cx) {
        // 编辑页开着时 Esc 先关它，再是传送门目的地弹层、演示白板弹窗、聚焦看（分层退）、播放（在子框里先退出这一层）。
        if self.crumbs.close_menu() {
        } else if self.portal_picker.is_open() {
            self.portal_picker.close();
        } else if self.read_board_picker.is_open() {
            self.read_board_picker.close();
        } else if self.page.close() || self.float_windows.esc() || self.focus.escape() || self.play_view.escape() {
        } else if self.toolbar.has_popup() {
            self.toolbar.dismiss();
        } else if self.tray.close() {
        } else if self.spot.active() {
            let h = Self::here(cx);
            self.spot.back(cx.snap, cx.theme, h);
        } else if self.sketch.tool != kb_scene::ui::InkTool::Select {
            // 拿着画笔 / 橡皮擦 / 套索 / 贴纸 / 卡片 / 文字 / 白板 / 传送门工具：放下，回到选取。
            self.sketch.tool = kb_scene::ui::InkTool::Select;
            self.sketch.live = None;
            self.portal_target = None;
            self.toolbar.dismiss();
        } else if self.linking.take().is_some() || self.edge_tags.close() || self.menu.close() || self.float.back() {
        } else if !self.gesture.selected.is_empty() || self.gesture.selected_edge.is_some() {
            self.gesture.selected_edge = None;
            self.gesture.selected.clear();
        } else if !cx
            .live
            .as_deref()
            .and_then(|l| l.stage.camera.here())
            .is_some_and(|h| cx.snap.instance(h).is_some_and(|i| kb_domain::board::map_of(cx.snap, i) == Some(h)))
        {
            self.close_sheet(cx);
        }
        if let Some(l) = cx.live.as_deref() {
            l.window.request_redraw();
        }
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
        } else if let [inst] = self.gesture.selected.iter().copied().collect::<Vec<_>>()[..] {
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
        let picked = self.gesture.selected.iter().copied().min().and_then(|i| cx.snap.instance(i));
        let target = match picked {
            Some(i) => Some((i.parent, i.region)),
            None => match self.place.last().and_then(|&f| cx.snap.instance(f)) {
                Some(frame) => Some((Some(frame.id), frame.region)),
                None => region_here(cx.snap, &l.stage, side).map(|r| (l.stage.camera.here(), r)),
            },
        };
        let Some((space, region)) = target else { return };
        let pinned: Vec<Id> = self.gesture.selected.iter().copied().collect();
        cx.out.send(Request::Arrange { space, region, pinned, spacing: cx.theme.layout.spacing });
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
}
