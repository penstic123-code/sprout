//! 白板每一帧画之前的准备和画白板本身：头一件事（地图、跳转、聊天栏、沉浸收放）、各后台缓存推一步、拖动预览、组装 `kb_scene::Ui` 画出白板，
//! 把后面几步要用的值收进 `Scene`；白板自己的指针样子也在这里。

use std::time::Duration;

use kb_domain::Id;
use kb_scene::{Ui, skins::Sounds};
use kb_ui::{Cursor, Layer};

use crate::{
    board_page::BoardPage,
    edit::Editing,
    media_probe::Probe,
    page::{Cx, Opens},
    player::Now,
    ops::Request,
};

/// 画完白板后留给下面几步的值（浮条、盖层页、编辑框、收尾都要用）。
pub(crate) struct Scene {
    /// 白板露出来那块（窗口左边是聊天栏），像素。
    pub area: [f32; 4],
    pub side: f32,
    pub covers: bool,
    pub picker_open: bool,
    pub drop_n: Option<usize>,
    pub now: f64,
    pub reduced: bool,
    pub here: Option<Id>,
    pub ai_moving: bool,
    pub pointer: Option<[f32; 2]>,
    /// 正在放的录音（没放就是 None）。
    pub track: Option<Now>,
    pub hop: Option<Duration>,
    /// 此刻是不是在拖动卡片。
    pub dragging: bool,
    pub board_held: Option<Cursor>,
    pub board_hover: Cursor,
    pub frame: kb_scene::board::Frame,
    /// 拖动中的卡片图元：画在托盘与工具条之上。
    pub drag_prims: Vec<kb_scene::draw::Prim>,
    /// 正改大小的那张卡。
    pub sizing_inst: Option<Id>,
    /// 没有聚焦的临时排布（聚焦时浮条不出）。
    pub spot_free: bool,
}

/// 正在放（或暂停在）的录音放到哪（源文件、0–1 的进度、是否暂停）：按探测到的时长折算，还没探测好就没有。
pub(crate) fn playing<'a>(track: &'a Option<Now>, probe: &'a Probe) -> Option<(&'a str, f32, bool)> {
    track.as_ref().and_then(|t| probe.shapes().get(&t.src).map(|s| (&*t.src, (t.pos.as_secs_f32() / s.secs.max(0.001)).clamp(0.0, 1.0), t.paused)))
}

impl BoardPage {
    /// 一帧开头要做的杂事：读地图镜头、待开的地图、没发的写入、待跳的去处、聊天栏收放（先于一切排版）。
    pub(crate) fn prepare(&mut self, cx: &mut Cx) -> bool {
        self.overlays.resume_study();
        if !self.maps_loaded {
            self.maps_loaded = true;
            cx.out.send(Request::MapViews);
        }
        if let Some(fid) = self.pending_map
            && cx.snap.instance(fid).is_some()
            && cx.live.as_deref().is_some_and(|l| l.stage.board.drawn().is_some_and(|c| c.spaces.at.contains_key(&fid)))
        {
            self.pending_map = None;
            self.switch_map(cx, Some(fid));
        }
        for req in self.pending_edits.drain(..) {
            cx.out.send(req);
        }
        if let Some(goto) = self.goto.take() {
            // 盖层页开着时白板不画、也不重建缓存：刚在目录里搬过卡就"在白板上看"，缓存还是旧位置。等它追上快照再跳。
            let stale = cx.live.as_deref().is_some_and(|l| l.stage.board.rev().is_some_and(|r| r < cx.snap.rev));
            match goto {
                Opens::Jump(_) | Opens::JumpInst(_) if stale => self.goto = Some(goto),
                Opens::Jump(node) => self.jump(cx, node),
                Opens::JumpInst(inst) => self.jump_to_inst(cx, inst),
                Opens::Focus(region) => self.focus_region(cx, region),
                Opens::Book(book) => self.overlays.read.open_book(cx.snap, book),
                // 聊天演示条（别的页上点的）：地图上的飞过去，演示板和别的单独的板一样开在白板上。
                Opens::Demo(frame) => _ = self.open_board(cx, frame),
                _ => {}
            }
        }
        if !self.dropped.is_empty() {
            let files = std::mem::take(&mut self.dropped);
            self.drop_files(cx, files, true);
        }
        // 窗口窄到放不下聊天面板：自动收起（先于一切排版；之后用户展开不再收回）。
        if let Some(l) = cx.live.as_deref() {
            let v = &l.stage.view;
            cx.chat.fit(cx.theme, [v.size[0] as f32, v.size[1] as f32], v.dpr as f32);
        }
        // 松开放到默认位置，留在本页。按住等一小会儿才切去选日期或指定摆放位置。
        use crate::cross_drop::{Source, Target};
        let cursor = cx.live.as_deref().filter(|l| l.uin.holding()).and_then(|l| l.cursor).map(|p| p.map(|v| v as f32));
        let dwell = cursor.and_then(|p| {
            let src = cx.nav.zones.source?;
            let goal = crate::cross_drop::target(cx.nav, src, p)?;
            match (src, goal) {
                (Source::Inbox, Target::Board) if self.overlays.inbox.carrying() => Some(goal),
                (Source::Board | Source::Tray, Target::Plan) if !self.covers() && !self.play_view.active() => Some(goal),
                _ => None,
            }
        });
        if let Some(goal) = dwell {
            let since = self.drop_hover.filter(|(prev, _)| *prev == goal).map(|(_, t)| t).unwrap_or_else(std::time::Instant::now);
            self.drop_hover = Some((goal, since));
            if since.elapsed().as_secs_f64() >= cx.theme.transition("drop_dwell").secs() {
                self.drop_hover = None;
                if goal == Target::Board {
                    let nodes = self.overlays.inbox.take_carry();
                    self.apply(cx, crate::overlays::Effect::HandOffDrag(nodes));
                } else {
                    let from = if self.tray.from_inbox() { Source::Inbox }
                        else if self.tray.dragging_cards() { Source::Tray } else { Source::Board };
                    let nodes = if self.tray.dragging_cards() {
                        self.tray.take_drag_cards(&self.overlays.inbox)
                    } else if let Some(l) = cx.live.as_deref().filter(|l| self.gesture.drag_offset(&l.stage.view).is_some()) {
                        self.gesture.lift(l.stage.board.drawn().map(|c| &*c.snap));
                        crate::canvas::card_nodes(cx.snap, self.gesture.lifted())
                    } else {
                        Vec::new()
                    };
                    if !nodes.is_empty() {
                        self.finish_edit(cx);
                        self.close_popups();
                        self.gesture.cancel();
                        self.overlays.plan.show();
                        cx.nav.mark(Opens::Plan);
                        self.overlays.plan.carry_external(nodes, from);
                    }
                }
            }
        } else {
            self.drop_hover = None;
        }
        // 沉浸页（闪卡复习、阅读、播放）开着：聊天面板先收起（左下角的圆钮还在，点了照常叫出来），关上时还原；导航退下。
        let zen = self.overlays.recall.studying() || self.overlays.read.zen() || self.play_view.shown();
        match (zen, self.zen_fold) {
            (true, None) => self.zen_fold = Some(std::mem::replace(&mut cx.chat.folded, true)),
            (false, Some(folded)) => {
                cx.chat.folded = folded;
                self.zen_fold = None;
            }
            _ => {}
        }
        zen
    }

    /// 沉浸里导航只在指针靠上时浮出来：闪卡复习和阅读（要能直接点去别的页）；播放是真沉浸，一直不出。
    pub(crate) fn nav_peek(&self) -> bool {
        !self.play_view.shown()
    }

    /// 推各后台缓存一步、算拖动预览、组装 `Ui` 画出白板。没有窗口（离屏之外）就是 None。
    pub(crate) fn scene(&mut self, cx: &mut Cx) -> Option<Scene> {
        let area64 = self.board_area(cx);
        let area = area64.map(|v| v as f32);
        let side = area[0];
        let covers = self.covers();
        let picker_open = self.picker_open();
        let drop_n = self.hover_imports(covers);
        let (theme, snap) = (cx.theme, cx.snap);
        let Some(l) = cx.live.as_deref_mut() else { return None };
        let now = l.start.elapsed().as_secs_f64();
        let reduced = crate::os_motion::reduced();
        // 聊天栏拖宽：白板露出来那块左边挪了多少，镜头跟着挪一半，那块的中心点不动。
        l.stage.view.pan[0] += f64::from(cx.chat.take_shift()) * l.stage.view.dpr / 2.0;
        // 相机飞一步；工具条按飞完的当前空间取后台结果。
        l.stage.begin(now, reduced);
        // AI 新放的卡落下、挪的卡滑过去（ai_motion.rs）：按白板正在画的那份快照比。
        let ai_moving = l.stage.board.drawn().is_some_and(|c| self.ai_motion.tick(&c.snap, snap.rev, cx.chat.turn.is_some(), self.gesture.sel.cards(), l.stage.view.zoom, theme, now, reduced));
        // 镜头跟着 AI 写的卡走（哪块板都一样）、讲完还原演示板（ai_board.rs）。
        self.ai.tick(cx.chat, snap, &mut l.stage, area64, self.ai_motion.written(), now, theme);
        let here = l.stage.camera.here();
        self.spot.poll(here);
        self.overlay.tick(l.stage.board.rev());
        // 拖动、框选时不算悬停，免得一路掠过的卡片都闪一下；鼠标落在 kb-ui 哪一层上（按钮下面可能压着别的卡）也不算。
        let pointer = l.cursor.filter(|_| !self.gesture.busy()).map(|p| p.map(|v| v as f32));
        let cursor = pointer.filter(|p| self.ui.top(*p) == Layer::BASE);
        if let Some(root) = l.surface.root.as_deref() {
            self.probe.tick(snap, root, theme.wave.points as usize, &l.window);
        }
        let w = l.window.clone();
        self.views.tick(snap, cx.cmd, theme, &cx.chat.pending, &Default::default(), move || w.request_redraw());
        let w = l.window.clone();
        self.comps.tick(snap, move || w.request_redraw());
        // 正在放（或暂停在）的录音放到哪：按探测到的时长折成 0–1（还没探测好就不画进度点）。
        let track = self.player.now();
        let audio_playing = playing(&track, &self.probe);
        // 播放中按波形步进、夹在 `[wave] hop` 里定时重画：白板红点和卡片内进度条/计时都能流畅跳动。
        let audio_hop = track
            .as_ref()
            .filter(|t| !t.paused)
            .and_then(|t| self.probe.shapes().get(&t.src))
            .map(|s| Duration::from_secs_f32((s.secs / theme.wave.points).clamp(theme.wave.hop[0], theme.wave.hop[1])));
        let drop_wake = self.drop_hover.map(|(_, since)| Duration::from_secs_f64(theme.transition("drop_dwell").secs()).saturating_sub(since.elapsed()));
        let hop = [audio_hop, drop_wake].into_iter().flatten().min();
        // 拖动预览：祖先也选中的卡跟着框走，不再自己加一次位移（和松手时 board_steps::lifted 同一份规则）。
        let drag = self.gesture.drag_offset(&l.stage.view);
        if drag.is_some() {
            self.gesture.lift(l.stage.board.drawn().map(|c| &*c.snap));
        }
        // 改大小：那张卡按预览尺寸画、中心按偏移挪（松手后白板画上新快照之前由覆盖接着画，overlay.rs）；手柄、对齐线、小签、框选框是编辑记号。
        let grab = crate::canvas::grab(theme, snap, &l.stage.board, &l.stage.view, self.gesture.sel.cards()).filter(|_| self.editing.is_none() && !self.sketch.active());
        let (board_held, board_hover) = self.board_cursor(l, grab, theme);
        let marks = self.gesture.marks(&l.stage.view, grab, l.cursor, &theme.edit, l.stage.view.dpr as f32);
        let sizing = self.gesture.sizing(&l.stage.view);
        let lifting = drag.map(|d| (self.gesture.lifted(), d));
        if self.leaving.as_ref().is_some_and(|e| !self.overlay.holds(e.inst)) {
            self.leaving = None;
        }
        let typing = match &mut self.editing {
            Some(Editing::Card(e)) => e.grown(theme, &l.stage.board),
            _ => self.leaving.as_mut().and_then(|e| e.grown(theme, &l.stage.board)),
        };
        // 边改边长往右、往下长：这张卡的中心多挪半个长出来的宽高（叠在 AI 动画的偏移上），左边和顶边不动。
        let mut shifted = self.ai_motion.offsets().cloned();
        if let Some((id, _, [dx, dy])) = typing.filter(|t| t.2 != [0.0, 0.0]) {
            let o = shifted.get_or_insert_default().entry(id).or_default();
            (o[0], o[1]) = (o[0] + dx, o[1] + dy);
        }
        let typing = typing.map(|(id, z, _)| (id, z));
        let mut ui = Ui {
            cursor,
            selected: self.gesture.sel.cards(),
            selected_strokes: self.gesture.sel.strokes(),
            shift: shifted.as_ref(),
            drag: match (&lifting, sizing) {
                (Some((ids, d)), _) => Some((ids, *d)),
                (None, Some((ids, d, _))) => Some((ids, d)),
                (None, None) => None,
            },
            size: sizing.map(|(_, _, z)| z).or(typing),
            marks,
            editing: match &self.editing {
                Some(Editing::Card(e)) => Some(e.inst),
                _ => None,
            },
            typed: match &self.editing {
                Some(Editing::Card(e)) => Some(e),
                _ => self.leaving.as_ref(),
            }
            .and_then(|e| e.typed().map(|c| (e.inst, c))),
            link: self.gesture.link(&l.stage.board),
            bend: self.gesture.bend(&l.stage.view),
            note_edit: match &self.editing {
                Some(Editing::Note(n)) => Some(&n.key),
                _ => None,
            },
            selected_edge: self.gesture.sel.edge(),
            ink: self.sketch.active(),
            focus: self.spot.view(),
            sketch: self.sketch.live.as_ref(),
            proposals: &cx.chat.proposals,
            sound: Sounds { shapes: Some(self.probe.shapes()), playing: audio_playing },
            views: Some(self.views.feeds()),
            lift: self.gesture.row_lift(),
            preview: self.float.preview(),
            hidden: self.play_view.hidden(),
        };
        self.overlay.fill(&mut ui, &l.stage.view);
        // 不透明全屏盖层（日程、闪卡、设置、收集盒、目录、全屏阅读）完全盖住白板时，跳过白板绘制，省去全部白板 CPU/GPU 开销。
        let opaque_cover = (covers && !self.overlays.read.zen())
            || self.overlays.recall.studying()
            || (self.overlays.read.zen() && !self.overlays.read.half());
        let mut frame = if opaque_cover {
            kb_scene::board::Frame { list: kb_scene::DrawList::default(), drag: Vec::new(), edit: None, animating: false, hover_wait: None }
        } else {
            // 渲染器解不开的图：照片卡近看画占位、远看退回白卡 + 标题。
            l.stage.board.set_missing(l.surface.missing_images());
            l.stage.draw(snap, theme, &ui, now)
        };
        // 非主动拖动（改大小或松手等待快照回写）时把卡片图元并回白板层；主动拖动时在下方浮到收集盒托盘与工具条之上。
        let drag_prims = if drag.is_some() {
            std::mem::take(&mut frame.drag)
        } else {
            frame.list.items.append(&mut frame.drag);
            Vec::new()
        };
        let (dragging, sizing_inst, spot_free) = (drag.is_some(), sizing.map(|(_, _, (id, _))| id), ui.focus.is_none());
        Some(Scene { area, side, covers, picker_open, drop_n, now, reduced, here, ai_moving, pointer, track, hop, dragging, board_held, board_hover, frame, drag_prims, sizing_inst, spot_free })
    }

    /// 白板自己的指针（别处的控件各报各的，kb-ui cursor.rs）：(正拖着时的样子, 只是指着时的样子)。
    pub(crate) fn board_cursor(&self, l: &crate::window::Live, grab: Option<crate::interact::Grab>, theme: &kb_theme::Theme) -> (Option<Cursor>, Cursor) {
        let handle = self.gesture.handle(grab, l.cursor, &theme.edit, l.stage.view.dpr as f32).map(|h| match h {
            [-1, -1] | [1, 1] => Cursor::ResizeNwSe,
            [1, -1] | [-1, 1] => Cursor::ResizeNeSw,
            [_, 0] => Cursor::ResizeEw,
            _ => Cursor::ResizeNs,
        });
        // 正拖着手柄时保持那个方向的双箭头，不换成握拳。
        let held = self.gesture.held_cursor().map(|c| handle.unwrap_or(c)).or(self.carried().then_some(Cursor::Grabbing));
        let hover = handle.or_else(|| {
            // 正编辑的卡里哪儿都是 I 形（按下归编辑，edit_press.rs）；长按交给拖动后才是握拳（上面的 held）。
            if self.in_editor(l) {
                return Some(Cursor::Text);
            }
            let p = l.cursor?.map(|v| v as f32);
            let (board, hits) = (l.stage.board.index(), l.stage.board.hits());
            if hits.play_at(p).is_some() || hits.wave_at(p).is_some() || hits.link_at(p).is_some() {
                return Some(Cursor::Hand);
            }
            // 拿着卡片 / 文字工具或指着卡片连接点：十字，提示可点按放置 / 拉线。
            if self.sketch.tool.places() || hits.anchor_at(p).is_some() {
                return Some(Cursor::Cross);
            }
            // 区域名点了飞过去：手形。名字画在卡上面（点中的顺序同 interact.rs），所以先问它。
            if board.name_at(p).is_some() {
                return Some(Cursor::Hand);
            }
            if board.top(p).is_some() {
                return None;
            }
            // 日历、时间线：能点的窗口名是手，画面空处能拖着翻页是张开的手。
            if matches!(hits.hit_at(p), Some(kb_scene::components::Hit::Nav(..))) {
                return Some(Cursor::Hand);
            }
            if hits.pager_at(p).is_some() {
                return Some(Cursor::Grab);
            }
            // 线上的把手能拖（张开的手），线本身点了选中（手）。
            if hits.edges.handle_at(p).is_some() { Some(Cursor::Grab) } else { hits.edges.near(p).map(|_| Cursor::Hand) }
        });
        (held, hover.unwrap_or_default())
    }
}
