//! 相机和路径（design/space-build.md「相机和路径」）：进了哪些框（`path`）、进出框时换坐标系、飞相机。
//! 视口永远是当前空间的局部坐标；进框 / 出框只换坐标系（`Viewport::rebase`），画面不跳。
//! 进出框只有一个入口：白板报的进入 / 退出（缩放越过门槛）、双击框、Esc、点面包屑、搜索跳转都走这里换路径，
//! 换完把当前空间交给白板（`Board::set_space`）。路径和视口是界面的临时状态，不存盘，打开从根空间开始。
//! 飞相机不自己插值：中心相对终点的偏移、缩放相对终点的倍数（取 log2）交给 kb-motion 走到 0。

use kb_domain::{Id, Snapshot};
use kb_layout::space::DEPTH;
use kb_motion::Motion;
use kb_scene::{Board, Viewport, space::Spaces};
use kb_theme::Theme;

/// 正在飞：终点是 `center`（当前空间坐标）落在屏幕点 `anchor`、缩放 `zoom`；到了再进 `into` 这一串框。
struct Flight {
    key: u64,
    center: [f64; 2],
    zoom: f64,
    anchor: [f64; 2],
    into: Vec<Id>,
}

#[derive(Default)]
pub struct Camera {
    /// 进了哪些框（框的实例 id，从外往里）；空 = 根空间。
    path: Vec<Id>,
    flight: Option<Flight>,
    glide: Motion<[f32; 2]>,
    lift: Motion<f32>,
    /// 每次起飞换一个新 key：kb-motion 的新轨道从起点出发，不接上一趟的尾巴。
    flights: u64,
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
        self.flight.is_some()
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.glide.reduced = on;
        self.lift.reduced = on;
    }

    /// 用户自己动手（平移、缩放、点按、聚焦、建卡）：停下正在飞的（不进框）。
    pub fn cancel(&mut self) {
        self.flight = None;
    }

    /// 回到根空间（聊天栏点白板预览：那里按根空间的世界坐标取景）。
    pub fn home(&mut self, board: &mut Board) {
        self.flight = None;
        self.path.clear();
        board.set_space(None);
    }

    /// 换上新快照后：路径按快照里当前框的 `parent` 链重算（撤销、改挂、拖出会改祖先）。
    /// 当前框还在，视口就还是它的局部坐标，只换祖先；当前框没了留给白板报退出（`follow` 的"没了"）。
    pub fn sync(&mut self, snap: &Snapshot) {
        let Some(here) = self.here() else { return };
        if find(snap, here).is_some() {
            self.path = chain(snap, here);
            self.path.push(here);
        }
    }

    /// 每帧画之前：飞一步；到了就进那一串框。snap 和 sp 是白板正在画的那一份（下标一致）。
    pub fn tick(&mut self, view: &mut Viewport, snap: &Snapshot, sp: &Spaces, board: &mut Board, now: f64, theme: &Theme) {
        let Some(f) = &self.flight else { return };
        let spec = theme.transition("camera");
        let o = self.glide.drive(f.key, [0.0, 0.0], spec, now);
        let z = self.lift.drive(f.key, 0.0, spec, now);
        self.glide.sweep();
        self.lift.sweep();
        view.zoom = f.zoom * 2f64.powf(z as f64);
        let (c, s) = ([f.center[0] + o[0] as f64, f.center[1] + o[1] as f64], view.scale());
        view.pan = [f.anchor[0] - c[0] * s, f.anchor[1] - c[1] * s];
        if o == [0.0, 0.0] && z == 0.0 {
            let into = std::mem::take(&mut self.flight).map(|f| f.into).unwrap_or_default();
            for g in into {
                self.step_in(g, view, snap, sp);
            }
            board.set_space(self.here());
        }
    }

    /// 白板这一帧报的进入 / 退出（缩放越过门槛、当前框没了）：换坐标系，画面不动。飞的路上不听，免得半路换系。
    pub fn follow(&mut self, enter: Option<Id>, exit: bool, view: &mut Viewport, snap: &Snapshot, sp: &Spaces, board: &mut Board) {
        if self.flight.is_some() {
            return;
        }
        if let Some(f) = enter {
            self.step_in(f, view, snap, sp);
        } else if exit {
            match self.path.last().and_then(|&f| transform(f, snap, sp)) {
                Some(t) => {
                    self.path.pop();
                    let (at, k) = back(t);
                    *view = view.rebase(at, k);
                }
                // 当前框没了（删掉、合并、撤销）：退到还在的那层祖先，对准它的内容中心（换不了系，画面跳一下）。
                None => {
                    while self.path.last().is_some_and(|&f| transform(f, snap, sp).is_none()) {
                        self.path.pop();
                    }
                    let cur = space_of(self.here(), sp);
                    view.center_on(if cur == 0 { crate::focus::home(snap) } else { sp.spaces[cur].origin });
                }
            }
        } else {
            return;
        }
        board.set_space(self.here());
    }

    /// 双击框：飞到它整个放进露出来的白板（`area` 屏幕矩形，聊天栏右边），到了进去。
    /// 框可以在第一层，也可以收在第一层展开的框里（第二层），那就一路进两层。
    pub fn fly_in(&mut self, frame: Id, view: &Viewport, snap: &Snapshot, sp: &Spaces, area: [f64; 4], now: f64, theme: &Theme) {
        let Some(&k) = sp.at.get(&frame) else { return };
        if sp.items[k].frame.is_none() {
            return;
        }
        let cur = space_of(self.here(), sp);
        // 从框往外走到当前空间，记下路上的框（从外往里进）。
        let mut into = vec![frame];
        let mut s = sp.items[k].space;
        for _ in 0..DEPTH {
            if s == cur {
                break;
            }
            let Some(o) = sp.spaces[s].owner else { return };
            into.push(snap.instances[sp.items[o].inst].id);
            s = sp.items[o].space;
        }
        into.reverse();
        let center = sp.pos_in(snap, k, cur);
        let size = sp.items[k].size.map(|v| v * sp.scale_of(sp.items[k].space) / sp.scale_of(cur));
        let fit = ((area[2] - area[0]) / size[0]).min((area[3] - area[1]) / size[1]) / view.dpr * theme.camera.fit;
        self.start(view, center, fit, area, into, now, theme);
    }

    /// Esc、点面包屑：退到第 `level` 层（0 = 根空间），画面不动；再飞到刚出来的那个框占整屏的 `[frame] exit` 倍
    /// （白板判断退出也按整屏），和一直缩小直到自己退出来是同一个样子。对准露出来的白板（area）的中心。
    pub fn fly_out(&mut self, level: usize, view: &mut Viewport, snap: &Snapshot, sp: &Spaces, board: &mut Board, area: [f64; 4], now: f64, theme: &Theme) {
        self.flight = None;
        let mut left = None;
        while self.path.len() > level {
            let Some(t) = self.path.last().and_then(|&f| transform(f, snap, sp)) else { break };
            left = self.path.pop();
            let (at, k) = back(t);
            *view = view.rebase(at, k);
        }
        board.set_space(self.here());
        let Some(k) = left.and_then(|f| sp.at.get(&f).copied()) else { return };
        let (pos, size) = (snap.instances[sp.items[k].inst].pos, sp.items[k].size);
        let ratio = (size[0] * view.dpr / view.size[0]).max(size[1] * view.dpr / view.size[1]);
        self.start(view, pos, theme.frame.exit as f64 / ratio, area, Vec::new(), now, theme);
    }

    /// 搜索跳转：路径设到这个实例的祖先（按快照里的 `parent`），视口对准它（它所在空间的坐标）。
    pub fn show(&mut self, inst: Id, zoom: f64, view: &mut Viewport, snap: &Snapshot, board: &mut Board) {
        let Some(i) = find(snap, inst) else { return };
        self.flight = None;
        self.path = chain(snap, inst);
        board.set_space(self.here());
        view.zoom = zoom;
        view.center_on(i.pos);
    }

    fn start(&mut self, view: &Viewport, center: [f64; 2], zoom: f64, area: [f64; 4], into: Vec<Id>, now: f64, theme: &Theme) {
        let anchor = [(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0];
        let c0 = view.to_world(anchor);
        self.flights += 1;
        let (key, spec) = (self.flights, theme.transition("camera"));
        self.glide.drive(key, [(c0[0] - center[0]) as f32, (c0[1] - center[1]) as f32], spec, now);
        self.lift.drive(key, (view.zoom / zoom).log2() as f32, spec, now);
        self.flight = Some(Flight { key, center, zoom, anchor, into });
    }

    /// 进一层：框 f 是当前空间的直接子项。
    fn step_in(&mut self, f: Id, view: &mut Viewport, snap: &Snapshot, sp: &Spaces) {
        if let Some((at, k)) = transform(f, snap, sp) {
            *view = view.rebase(at, k);
            self.path.push(f);
        }
    }
}

fn find(snap: &Snapshot, id: Id) -> Option<&kb_domain::Instance> {
    snap.instances.binary_search_by_key(&id, |i| i.id).ok().map(|k| &snap.instances[k])
}

/// 实例的祖先框（按快照里的 `parent`，从外往里，不含它自己）：搜索跳转和换快照后重算路径共用。
fn chain(snap: &Snapshot, inst: Id) -> Vec<Id> {
    let mut path = Vec::new();
    let mut at = find(snap, inst).and_then(|i| i.parent);
    while let Some(p) = at.filter(|_| path.len() < DEPTH) {
        path.push(p);
        at = find(snap, p).and_then(|f| f.parent);
    }
    path.reverse();
    path
}

/// 框 f 的"里面 → 外面"：外面的坐标 = at + 里面的坐标 · k（kb-scene `Spaces::up` 的同一个换算）。
fn transform(f: Id, snap: &Snapshot, sp: &Spaces) -> Option<([f64; 2], f64)> {
    let &k = sp.at.get(&f)?;
    let o = sp.spaces[sp.items[k].frame?].origin;
    let (pos, s) = (snap.instances[sp.items[k].inst].pos, sp.config.geometry.scale);
    Some(([pos[0] - o[0] * s, pos[1] - o[1] * s], s))
}

/// 反过来："外面 → 里面"。
fn back((at, k): ([f64; 2], f64)) -> ([f64; 2], f64) {
    ([-at[0] / k, -at[1] / k], 1.0 / k)
}

/// 当前空间在 `Spaces` 里的下标（根空间 0）。
fn space_of(here: Option<Id>, sp: &Spaces) -> usize {
    here.and_then(|f| sp.at.get(&f)).and_then(|&k| sp.items[k].frame).unwrap_or(0)
}
