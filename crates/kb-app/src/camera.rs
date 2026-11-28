//! 相机和路径（design/space-build.md「相机和路径」）：进了哪些框（`path`）、进出框时换坐标系、飞相机。
//! 视口永远是当前空间的局部坐标；进框 / 出框只换坐标系（`Viewport::rebase`），画面不跳。
//! 进出框只有一个入口：白板报的进入 / 退出（缩放越过门槛）、双击框、Esc、点面包屑、搜索跳转都走这里换路径，
//! `path` 是当前空间唯一的来源：白板每帧从这里收 `here`（`Board::frame`），自己不存。路径和视口是界面的临时状态，不存盘，打开从根空间开始。
//! 飞相机不自己插值：中心相对终点的偏移、缩放相对终点的倍数（取 log2）交给 kb-motion 走到 0。
//! 子白板（ui-redesign.md「白板编辑规矩」子白板）：进 = 飞到框铺满（[camera] fill 留白，[motion] subboard_fly）再换层；退 = 先换层再飞回，
//! 和交叉淡化同时走（两段时长相加）。换层（双击、Esc、面包屑这几条路，不含缩放越过门槛）记一个 `Switch`，stage.rs 收去做交叉淡化（subboard.rs）。

use std::collections::HashMap;

use kb_domain::{Id, Snapshot};
use kb_layout::space::ancestors;
use kb_motion::{Motion, Springs};
use kb_scene::{Viewport, cull::Cull, space::SpaceView};
use kb_theme::{Spring, Theme, Transition};

/// 白板这一帧临时摆的位置（树状图 / 聚焦：实例 id → 当前空间的坐标）；框画在那里，进出框就按画出来的位置换坐标系，画面才不跳。
pub type Shown<'a> = Option<&'a HashMap<Id, [f64; 2]>>;

/// 换了一层：进去还是退回来。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    In,
    Out,
}

/// 正在飞：终点是 `center`（当前空间坐标）落在屏幕点 `anchor`、缩放 `zoom`，走 `spec`；到了再进 `into` 这一串框。
struct Flight {
    key: u64,
    spec: Transition,
    center: [f64; 2],
    zoom: f64,
    anchor: [f64; 2],
    into: Vec<Id>,
}

/// 记下来的镜头：路径 + 视口的平移和缩放（AI 演示开讲前记、讲完还原，design/ai-demo.md「镜头跟随」）。
#[derive(Clone, Debug)]
pub struct Shot {
    path: Vec<Id>,
    pan: [f64; 2],
    zoom: f64,
}

/// 滚轮 / 键盘缩放的弹簧目标：按 log2(zoom) 走 [motion.spring.zoom]，每帧绕鼠标锚点缩放到位。
struct ZoomGoal {
    target: f64,
    anchor: [f64; 2],
    bounds: [f64; 2],
    spec: Spring,
    started: bool,
}

#[derive(Default)]
pub struct Camera {
    /// 进了哪些框（框的实例 id，从外往里）；空 = 根空间。
    path: Vec<Id>,
    /// 按画出来的位置进的框 → 进去时它画在外面空间的哪里；退出时照同一个位置换回去（只在树状图还开着时用）。
    pins: HashMap<Id, [f64; 2]>,
    flight: Option<Flight>,
    glide: Motion<[f32; 2]>,
    lift: Motion<f32>,
    /// 滚轮 / 键盘平滑缩放。
    zoom_goal: Option<ZoomGoal>,
    zoom_spring: Springs,
    last_now: Option<f64>,
    /// 每次起飞换一个新 key：kb-motion 的新轨道从起点出发，不接上一趟的尾巴。
    flights: u64,
    /// 刚换了一层（和绕哪一点做交叉淡化，屏幕像素）：stage.rs 下一次画时收走。
    switched: Option<(Switch, [f64; 2])>,
}

impl Camera {
    pub fn path(&self) -> &[Id] {
        &self.path
    }

    /// 当前空间（框的实例 id；None = 根空间）。
    pub fn here(&self) -> Option<Id> {
        self.path.last().copied()
    }

    pub fn flying(&self) -> bool {
        self.flight.is_some() || self.zoom_goal.is_some()
    }

    /// 收走"刚换了一层"（stage.rs 每帧问一次）。
    pub fn take_switch(&mut self) -> Option<(Switch, [f64; 2])> {
        self.switched.take()
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.glide.reduced = on;
        self.lift.reduced = on;
        self.zoom_spring.reduced = on;
    }

    /// 用户自己动手（平移、点按、聚焦、建卡）：停下正在飞的和平滑缩放（不进框）。
    pub fn cancel(&mut self) {
        self.flight = None;
        self.zoom_goal = None;
    }

    /// 滚轮 / 键盘平滑缩放：绕屏幕锚点 `at` 叠乘倍数 `factor`，走 [motion.spring.zoom]；减少动态效果时立刻到位。
    pub fn zoom_by(&mut self, view: &mut Viewport, at: [f64; 2], factor: f64, bounds: [f64; 2], spec: Spring) {
        self.flight = None;
        if self.zoom_spring.reduced {
            self.zoom_goal = None;
            view.zoom_at(at, factor, bounds);
            return;
        }
        let base = self.zoom_goal.as_ref().map_or(view.zoom, |g| g.target);
        let target = (base * factor).clamp(bounds[0], bounds[1]);
        let started = if self.zoom_goal.is_none() {
            let reduced = self.zoom_spring.reduced;
            self.zoom_spring = Springs::default();
            self.zoom_spring.reduced = reduced;
            self.zoom_spring.hold(0, view.zoom.log2() as f32, 0.0);
            false
        } else {
            self.zoom_goal.as_ref().is_some_and(|g| g.started)
        };
        self.zoom_goal = Some(ZoomGoal { target, anchor: at, bounds, spec, started });
    }

    /// 回到根空间（聊天栏点白板预览：那里按根空间的世界坐标取景）。
    pub fn home(&mut self) {
        self.flight = None;
        self.zoom_goal = None;
        self.path.clear();
        self.pins.clear();
    }

    /// 换上新快照后：路径按快照里当前框的 `parent` 链重算（撤销、改挂、拖出会改祖先）。
    /// 当前框还在，视口就还是它的局部坐标，只换祖先；当前框没了留给白板报退出（`follow` 的"没了"）。
    pub fn sync(&mut self, snap: &Snapshot) {
        let Some(here) = self.here() else { return };
        if snap.instance(here).is_some() {
            self.path = chain(snap, here);
            self.path.push(here);
        }
    }

    /// 每帧画之前：推进平滑缩放或飞一步；到了就进那一串框。c 是白板正在画的那一份缓存（快照和空间下标一致）。
    pub fn tick(&mut self, view: &mut Viewport, c: &Cull, shown: Shown, now: f64) {
        let dt = self.last_now.map_or(1.0 / 60.0, |p| (now - p).clamp(1.0 / 240.0, 0.05)) as f32;
        self.last_now = Some(now);
        if let Some(g) = &mut self.zoom_goal {
            let step = if g.started { dt } else { g.started = true; 1.0 / 60.0 };
            let log_z = self.zoom_spring.drive(0, g.target.log2() as f32, g.spec, step);
            let next = 2f64.powf(log_z as f64);
            if view.zoom > 0.0 {
                view.zoom_at(g.anchor, next / view.zoom, g.bounds);
            }
            if !self.zoom_spring.sweep() {
                self.zoom_goal = None;
            }
        }
        let (snap, sp) = (&*c.snap, &c.spaces);
        let Some(f) = &self.flight else { return };
        let o = self.glide.drive(f.key, [0.0, 0.0], f.spec, now);
        let z = self.lift.drive(f.key, 0.0, f.spec, now);
        self.glide.sweep();
        self.lift.sweep();
        view.zoom = f.zoom * 2f64.powf(z as f64);
        let (c, s) = ([f.center[0] + o[0] as f64, f.center[1] + o[1] as f64], view.scale());
        view.pan = [f.anchor[0] - c[0] * s, f.anchor[1] - c[1] * s];
        if o == [0.0, 0.0] && z == 0.0 {
            let Some(f) = self.flight.take() else { return };
            if !f.into.is_empty() {
                self.switched = Some((Switch::In, f.anchor));
            }
            self.enter_all(f.into, view, snap, sp, shown);
        }
    }

    /// 白板这一帧报的进入 / 退出（缩放越过门槛、当前框没了）：换坐标系，画面不动。飞的路上不听，免得半路换系。
    pub fn follow(&mut self, enter: Option<Id>, exit: bool, view: &mut Viewport, c: &Cull, shown: Shown) {
        let (snap, sp) = (&*c.snap, &c.spaces);
        if self.flight.is_some() {
            return;
        }
        if let Some(f) = enter {
            self.step_in(f, view, snap, sp, None);
        } else if exit {
            match self.path.last().and_then(|&f| transform(f, snap, sp, self.pin(f, shown))) {
                Some(t) => {
                    self.pop();
                    let (at, k) = back(t);
                    *view = view.rebase(at, k);
                    self.rescale_zoom(view.zoom, k);
                }
                // 当前框没了（删掉、合并、撤销）：退到还在的那层祖先，对准它的内容中心（换不了系，画面跳一下）。
                None => {
                    while self.path.last().is_some_and(|&f| transform(f, snap, sp, None).is_none()) {
                        self.pop();
                    }
                    let cur = space_of(self.here(), sp);
                    view.center_on(if cur == 0 { crate::focus::home(snap) } else { sp.spaces[cur].origin });
                }
            }
        }
    }

    /// 双击框：飞到它铺满露出来的白板（`area` 屏幕矩形，聊天栏右边；四周留 [camera] fill），到了进去。
    /// 框可以在第一层，也可以收在第一层展开的框里（第二层），那就一路进两层。
    pub fn fly_in(&mut self, frame: Id, view: &Viewport, c: &Cull, area: [f64; 4], shown: Shown, now: f64, theme: &Theme) {
        let (snap, sp) = (&*c.snap, &c.spaces);
        let Some(&k) = sp.at.get(&frame) else { return };
        if sp.items[k].frame.is_none() {
            return;
        }
        let cur = space_of(self.here(), sp);
        // 从框往外走到当前空间，记下路上的框（从外往里进）；走到根空间也没碰到当前空间就不飞。
        let up: Vec<usize> = sp.ancestors(k).collect();
        let Some(n) = up.iter().position(|&x| sp.items[x].space == cur) else { return };
        let into = up[..=n].iter().rev().map(|&x| snap.instances[sp.items[x].inst].id).collect();
        // 框画在临时位置（按原大小）就飞到那里；否则按它真实的位置和比例。
        let (center, size) = match shown.and_then(|s| s.get(&frame)) {
            Some(&t) => (t, sp.items[k].size),
            None => (sp.pos_in(snap, k, cur), sp.items[k].size.map(|v| v * sp.scale_of(sp.items[k].space) / sp.scale_of(cur))),
        };
        let ([top, bottom, side], d) = (theme.camera.fill, view.dpr);
        let inner = [area[0] + side * d, area[1] + top * d, area[2] - side * d, area[3] - bottom * d];
        let fit = ((inner[2] - inner[0]) / size[0]).min((inner[3] - inner[1]) / size[1]) / d;
        self.start(view, center, fit, inner, into, theme.transition("subboard_fly"), now);
    }

    /// Esc、点面包屑：退到第 `level` 层（0 = 根空间），画面不动；再飞到刚出来的那个框占整屏的 `[frame] exit` 倍
    /// （白板判断退出也按整屏），和一直缩小直到自己退出来是同一个样子。对准露出来的白板（area）的中心。
    /// 飞和交叉淡化同时走，时长是 subboard_fly + subboard_fade（样张"退回反着走"）。
    pub fn fly_out(&mut self, level: usize, view: &mut Viewport, c: &Cull, area: [f64; 4], shown: Shown, now: f64, theme: &Theme) {
        let (snap, sp) = (&*c.snap, &c.spaces);
        self.flight = None;
        self.zoom_goal = None;
        let (mut left, mut left_pin) = (None, None);
        while self.path.len() > level {
            let Some(t) = self.path.last().and_then(|&f| transform(f, snap, sp, self.pin(f, shown))) else { break };
            let pin = self.path.last().and_then(|&f| self.pin(f, shown));
            left = self.pop();
            left_pin = pin;
            let (at, k) = back(t);
            *view = view.rebase(at, k);
        }
        let Some(k) = left.and_then(|f| sp.at.get(&f).copied()) else { return };
        let (pos, size) = (left_pin.unwrap_or(snap.instances[sp.items[k].inst].pos), sp.items[k].size);
        let ratio = (size[0] * view.dpr / view.size[0]).max(size[1] * view.dpr / view.size[1]);
        let (fly, fade) = (theme.transition("subboard_fly"), theme.transition("subboard_fade"));
        self.switched = Some((Switch::Out, [(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]));
        self.start(view, pos, theme.frame.exit as f64 / ratio, area, Vec::new(), Transition { ms: fly.ms + fade.ms, ..fly }, now);
    }

    /// 直接进到框 frame 里面（演示板：它不在主白板上，没法飞进去）：路径 = 它的祖先 + 它，
    /// 视口对准框里的东西，缩放到它们占 area（屏幕矩形）短边的 fill。框里还空着就照原缩放对准原点。
    pub fn open(&mut self, frame: Id, fill: f64, area: [f64; 4], view: &mut Viewport, c: &Cull) {
        let (snap, sp) = (&*c.snap, &c.spaces);
        let Some(space) = sp.at.get(&frame).and_then(|&k| sp.items[k].frame) else { return };
        self.flight = None;
        self.zoom_goal = None;
        self.path = chain(snap, frame);
        self.path.push(frame);
        self.pins.clear();
        let rects: Vec<[f64; 4]> = sp.spaces[space].children.iter().map(|&k| {
            let (p, h) = (snap.instances[sp.items[k].inst].pos, sp.items[k].size.map(|v| v / 2.0));
            [p[0] - h[0], p[1] - h[1], p[0] + h[0], p[1] + h[1]]
        }).collect();
        let Some(b) = rects.into_iter().reduce(|a, r| [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[2]), a[3].max(r[3])]) else {
            view.center_on([0.0; 2]);
            return;
        };
        let d = view.dpr;
        view.zoom = (((area[2] - area[0]) / (b[2] - b[0])).min((area[3] - area[1]) / (b[3] - b[1])) * fill / d).min(view.zoom.max(1.0));
        let mid = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        // 对准露出来的白板（area）的中心，不是整窗的中心。
        let off = [((area[0] + area[2]) / 2.0 - view.size[0] / 2.0) / (view.zoom * d), ((area[1] + area[3]) / 2.0 - view.size[1] / 2.0) / (view.zoom * d)];
        view.center_on([mid[0] - off[0], mid[1] - off[1]]);
    }

    /// 记下此刻的路径和视口。
    pub fn save(&self, view: &Viewport) -> Shot {
        Shot { path: self.path.clone(), pan: view.pan, zoom: view.zoom }
    }

    /// 回到记下的镜头。路径上的框有没了的（讲的时候删了、撤销了）就回根空间、对准主白板，不进一层不存在的框。
    pub fn restore(&mut self, shot: &Shot, view: &mut Viewport, snap: &Snapshot) {
        self.flight = None;
        self.zoom_goal = None;
        self.pins.clear();
        if shot.path.iter().all(|&f| snap.instance(f).is_some()) {
            self.path.clone_from(&shot.path);
            (view.pan, view.zoom) = (shot.pan, shot.zoom);
        } else {
            self.path.clear();
            view.center_on(crate::focus::home(snap));
        }
    }

    /// 搜索跳转：路径设到这个实例的祖先（按快照里的 `parent`），视口对准它（它所在空间的坐标）。
    pub fn show(&mut self, inst: Id, zoom: f64, view: &mut Viewport, snap: &Snapshot) {
        let Some(i) = snap.instance(inst) else { return };
        self.flight = None;
        self.zoom_goal = None;
        self.path = chain(snap, inst);
        self.pins.clear();
        view.zoom = zoom;
        view.center_on(i.pos);
    }

    /// 跳到实例 `inst`：尽量在当前空间或无跳变退回到公共祖先空间后平滑飞过去（中心落在 `area` 正中、缩放不小于 `zoom`）；
    /// 若目标在根空间不画的独立演示板里且当前不在该路径，直接切入并对准 `area` 正中。
    #[allow(clippy::too_many_arguments)]
    pub fn jump_to(&mut self, inst: Id, zoom: f64, area: [f64; 4], view: &mut Viewport, c: &Cull, shown: Shown, now: f64, theme: &Theme) {
        let (snap, sp) = (&*c.snap, &c.spaces);
        let Some(&k) = sp.at.get(&inst) else {
            self.show_in(inst, zoom, area, view, snap);
            return;
        };
        let target_chain = chain(snap, inst);
        let common = self.path.iter().zip(&target_chain).take_while(|(a, b)| a == b).count();
        let target_root = target_chain.first().copied().unwrap_or(inst);
        let in_demo = snap.instance(target_root).and_then(|i| snap.nodes.get(&i.node)).is_some_and(kb_domain::demo::is_demo);
        if in_demo && common == 0 {
            self.show_in(inst, zoom, area, view, snap);
            return;
        }
        // 无跳变退回到公共祖先空间（只换坐标系，画面不动），再一路平滑飞到目标卡片。
        self.flight = None;
        self.zoom_goal = None;
        while self.path.len() > common {
            let Some(t) = self.path.last().and_then(|&f| transform(f, snap, sp, self.pin(f, shown))) else {
                self.show_in(inst, zoom, area, view, snap);
                return;
            };
            self.pop();
            let (at, scale) = back(t);
            *view = view.rebase(at, scale);
        }
        let cur = space_of(self.here(), sp);
        let center = sp.pos_in(snap, k, cur);
        let rel = sp.scale_of(sp.items[k].space) / sp.scale_of(cur);
        let target_zoom = view.zoom.max(zoom / rel.max(1e-6)).clamp(theme.view.zoom_min, theme.view.zoom_max);
        self.start(view, center, target_zoom, area, Vec::new(), theme.transition("subboard_fly"), now);
    }

    /// 直接切到目标实例所在空间并对准 `area` 正中（用于不在主白板树里的演示板）。
    fn show_in(&mut self, inst: Id, zoom: f64, area: [f64; 4], view: &mut Viewport, snap: &Snapshot) {
        let Some(i) = snap.instance(inst) else { return };
        self.flight = None;
        self.zoom_goal = None;
        self.path = chain(snap, inst);
        self.pins.clear();
        view.zoom = zoom;
        let s = view.scale();
        let anchor = [(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0];
        view.pan = [anchor[0] - i.pos[0] * s, anchor[1] - i.pos[1] * s];
    }

    /// 飞到当前空间的点 center 落在 area（屏幕矩形）正中、缩放 zoom，不进框：远看时新建的卡要飞到读得清的大小（canvas.rs `create_at`）。
    /// 和进框同一段飞（[motion] subboard_fly）。
    pub fn fly_to(&mut self, view: &Viewport, center: [f64; 2], zoom: f64, area: [f64; 4], now: f64, theme: &Theme) {
        self.start(view, center, zoom, area, Vec::new(), theme.transition("subboard_fly"), now);
    }

    #[allow(clippy::too_many_arguments)]
    fn start(&mut self, view: &Viewport, center: [f64; 2], zoom: f64, area: [f64; 4], into: Vec<Id>, spec: Transition, now: f64) {
        self.zoom_goal = None;
        let anchor = [(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0];
        let c0 = view.to_world(anchor);
        self.flights += 1;
        let key = self.flights;
        self.glide.drive(key, [(c0[0] - center[0]) as f32, (c0[1] - center[1]) as f32], spec, now);
        self.lift.drive(key, (view.zoom / zoom).log2() as f32, spec, now);
        self.flight = Some(Flight { key, spec, center, zoom, anchor, into });
    }

    /// 进一层：框 f 是当前空间的直接子项。
    /// pin：框画在外面空间的这个位置（树状图），就按它换坐标系；None 是按真实位置。
    fn step_in(&mut self, f: Id, view: &mut Viewport, snap: &Snapshot, sp: &SpaceView, pin: Option<[f64; 2]>) {
        if let Some((at, k)) = transform(f, snap, sp, pin) {
            *view = view.rebase(at, k);
            self.rescale_zoom(view.zoom, k);
            self.path.push(f);
            match pin {
                Some(p) => self.pins.insert(f, p),
                None => self.pins.remove(&f),
            };
        }
    }

    /// 进出子白板换坐标系后缩放乘了 k：同步调整正在走的平滑缩放目标，跨层缩放不跳。
    fn rescale_zoom(&mut self, cur_zoom: f64, k: f64) {
        if (k - 1.0).abs() <= 1e-6 {
            return;
        }
        if let Some(g) = &mut self.zoom_goal {
            g.target = (g.target * k).clamp(g.bounds[0], g.bounds[1]);
            let reduced = self.zoom_spring.reduced;
            self.zoom_spring = Springs::default();
            self.zoom_spring.reduced = reduced;
            self.zoom_spring.hold(0, cur_zoom.log2() as f32, 0.0);
        }
    }

    /// 飞到了：进那一串框。最里面的框画在临时位置时，一步换到它里面（外面几层只记路径），画面才不跳；否则一层层按真实位置进。
    fn enter_all(&mut self, into: Vec<Id>, view: &mut Viewport, snap: &Snapshot, sp: &SpaceView, shown: Shown) {
        let Some((&last, outer)) = into.split_last() else { return };
        match shown.and_then(|s| s.get(&last)) {
            Some(&t) => {
                self.path.extend(outer);
                self.step_in(last, view, snap, sp, Some(t));
            }
            None => into.into_iter().for_each(|g| self.step_in(g, view, snap, sp, None)),
        }
    }

    /// 退出这个框时用的位置：树状图还开着（shown）才按进来时画的位置，不然按真实位置。
    fn pin(&self, f: Id, shown: Shown) -> Option<[f64; 2]> {
        shown.and_then(|_| self.pins.get(&f).copied())
    }

    fn pop(&mut self) -> Option<Id> {
        let f = self.path.pop()?;
        self.pins.remove(&f);
        Some(f)
    }
}

/// 实例的祖先框（按快照里的 `parent`，从外往里，不含它自己）：搜索跳转和换快照后重算路径共用。
fn chain(snap: &Snapshot, inst: Id) -> Vec<Id> {
    let mut path: Vec<Id> = ancestors(snap, inst).skip(1).map(|i| i.id).collect();
    path.reverse();
    path
}

/// 框 f 的"里面 → 外面"：外面的坐标 = at + 里面的坐标 · k。at 是里面原点经 `SpaceView::up`（kb-layout 那一份公式）换到外面的位置。
/// 框的中心用 pin（动画中、树状图里画在临时位置）或快照里的位置，所以不能直接用只认快照的 `convert`。
fn transform(f: Id, snap: &Snapshot, sp: &SpaceView, pin: Option<[f64; 2]>) -> Option<([f64; 2], f64)> {
    let &k = sp.at.get(&f)?;
    let pos = pin.unwrap_or(snap.instances[sp.items[k].inst].pos);
    Some((sp.up(sp.items[k].frame?, pos, [0.0; 2]), sp.config.geometry.scale))
}

/// 反过来："外面 → 里面"。
fn back((at, k): ([f64; 2], f64)) -> ([f64; 2], f64) {
    ([-at[0] / k, -at[1] / k], 1.0 / k)
}

/// 当前空间在 `SpaceView` 里的下标（根空间 0）。
fn space_of(here: Option<Id>, sp: &SpaceView) -> usize {
    here.and_then(|f| sp.at.get(&f)).and_then(|&k| sp.items[k].frame).unwrap_or(0)
}
