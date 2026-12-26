//! 相机（design/map.md「镜头和导航」）：主地图只有一个空间，镜头只会飞。不在地图上的板（演示板、收集盒里的板，kb-domain board.rs `on_map`）
//! 单独打开（`sheet`）：打开直接切过去；Esc、点"首页"关掉，回到打开前的地图镜头。
//! `sheet` 是当前空间唯一的来源：白板每帧从这里收 `here`（`Board::frame`），自己不存。它和视口是界面的临时状态，不存盘，打开从根空间开始。
//! 飞到框和飞到全部是同一件事（装下一个矩形，四周留 [camera] fill）。飞相机不自己插值：中心相对终点的偏移、缩放相对终点的倍数（取 log2）交给 kb-motion 走到 0。

use kb_domain::{Id, Snapshot};
use kb_layout::space::ancestors;
use kb_motion::{Motion, Springs};
use kb_scene::{Viewport, cull::Cull};
use kb_theme::{Spring, Theme, Transition};

/// 正在飞：终点是 `center`（当前空间坐标）落在屏幕点 `anchor`、缩放 `zoom`，走 `spec`。
struct Flight {
    key: u64,
    spec: Transition,
    center: [f64; 2],
    zoom: f64,
    anchor: [f64; 2],
}

/// 打开单独的板之前的地图镜头（视口的平移和缩放）。
pub(crate) type Under = Option<([f64; 2], f64)>;

/// 记下来的镜头：开着哪张地图 / 单独的板（None = 主地图）、它下面的地图镜头、视口的平移和缩放
/// （AI 演示开讲前记、讲完还原，design/ai-demo.md「镜头跟随」；返回栈，design/map.md 第 5 节）。
#[derive(Clone, Debug)]
pub struct Shot {
    /// 所在地图 / 单独打开的板的框实例 id；None = 主地图。
    pub(crate) sheet: Option<Id>,
    pub(crate) under: Under,
    pub(crate) pan: [f64; 2],
    pub(crate) zoom: f64,
}

impl Shot {
    /// 这个镜头属于哪张地图 / 单独打开的板（None = 主地图）。
    pub fn map(&self) -> Option<Id> {
        self.sheet
    }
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
    /// 单独打开着的板（不在地图上的最外层框的实例 id）；None = 主地图。
    sheet: Option<Id>,
    under: Under,
    flight: Option<Flight>,
    glide: Motion<[f32; 2]>,
    lift: Motion<f32>,
    /// 滚轮 / 键盘平滑缩放。
    zoom_goal: Option<ZoomGoal>,
    zoom_spring: Springs,
    last_now: Option<f64>,
    /// 每次起飞换一个新 key：kb-motion 的新轨道从起点出发，不接上一趟的尾巴。
    flights: u64,
}

impl Camera {
    /// 当前空间（单独打开着的板的框实例 id；None = 主地图的根空间）。
    pub fn here(&self) -> Option<Id> {
        self.sheet
    }

    pub fn flying(&self) -> bool {
        self.flight.is_some() || self.zoom_goal.is_some()
    }

    /// 这一趟飞完时的缩放（没在飞就是现在的）：先飞到框、紧接着改飞板里的几张卡时，缩放接框的。
    pub fn goal_zoom(&self, view: &Viewport) -> f64 {
        self.flight.as_ref().map_or(view.zoom, |f| f.zoom)
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.glide.reduced = on;
        self.lift.reduced = on;
        self.zoom_spring.reduced = on;
    }

    /// 用户自己动手（平移、点按、聚焦、建卡）：停下正在飞的和平滑缩放。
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

    /// 换到另一张地图（None = 主地图，Some(id) = 独立地图框实例）：直接切换，不做换层动画。
    /// 调用方在切换前后自行读写 `map_state` 镜头。
    pub fn switch_map(&mut self, map: Option<Id>) {
        self.cancel();
        self.sheet = map;
        self.under = None;
    }

    /// 不飞，直接把视口对准当前空间的点 `center`、缩放 `zoom`（落在 `area` 正中）。
    pub fn look_at(&mut self, view: &mut Viewport, zoom: f64, center: [f64; 2], area: [f64; 4], theme: &Theme) {
        self.cancel();
        let zoom = zoom.clamp(theme.view.zoom_min, theme.view.zoom_max);
        look(view, zoom, center, area);
    }

    /// 首次打开一张地图（`map_state` 里还没有记录）：不飞，直接装下当前地图的全部内容；空地图则对准原点。
    pub fn fit_all_instant(&mut self, view: &mut Viewport, c: &Cull, area: [f64; 4], theme: &Theme) {
        self.cancel();
        let space = self.sheet.and_then(|f| c.spaces.at.get(&f)).and_then(|&k| c.spaces.items[k].frame).unwrap_or(0);
        match contents(c, space, None) {
            Some(b) => {
                let (inner, zoom) = fitted([(b[2] - b[0]).max(1.0), (b[3] - b[1]).max(1.0)], view.dpr, area, theme);
                let zoom = zoom.min(theme.view.reading).max(theme.view.zoom_min);
                look(view, zoom, [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], inner);
            }
            None => {
                let center = if self.sheet.is_some() { [0.0; 2] } else { crate::focus::home(&c.snap) };
                look(view, theme.view.zoom_start, center, area);
            }
        }
    }

    /// 当前视口在 `area` 中心对应的世界坐标（存 `map_state` 用）。
    pub fn center_of(view: &Viewport, area: [f64; 4]) -> [f64; 2] {
        view.to_world(middle(area))
    }

    /// 换到另一块单独的板（None = 回主地图）：离开地图时记下地图镜头，回地图时放回去。
    fn switch(&mut self, sheet: Option<Id>, view: &mut Viewport) {
        self.cancel();
        if self.sheet.is_none() && sheet.is_some() {
            self.under = Some((view.pan, view.zoom));
        }
        self.sheet = sheet;
        if sheet.is_none()
            && let Some((pan, zoom)) = self.under.take()
        {
            (view.pan, view.zoom) = (pan, zoom);
        }
    }

    /// Esc、点"首页"：关掉单独打开的板，回到打开前的地图镜头。本来就在地图上返回 false。
    pub fn close(&mut self, view: &mut Viewport) -> bool {
        let open = self.sheet.is_some();
        if open {
            self.switch(None, view);
        }
        open
    }

    /// 回主地图、镜头由调用方接着摆（聚焦一块区域按世界坐标取景）。
    pub fn home(&mut self) {
        self.cancel();
        (self.sheet, self.under) = (None, None);
    }

    /// 换上新快照后：单独打开的板没了（删掉、撤销）或被收回主地图了就回主地图。
    pub fn sync(&mut self, snap: &Snapshot, view: &mut Viewport) {
        if self.sheet.is_some_and(|f| snap.instance(f).is_none_or(|i| kb_domain::board::on_map(snap, i))) {
            self.close(view);
        }
    }

    /// 每帧画之前：推进平滑缩放或飞一步。
    pub fn tick(&mut self, view: &mut Viewport, now: f64) {
        let dt = self.last_now.map_or(1.0 / 60.0, |p| (now - p).max(1.0 / 240.0)) as f32;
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
        let Some(f) = &self.flight else { return };
        let o = self.glide.drive(f.key, [0.0, 0.0], f.spec, now);
        let z = self.lift.drive(f.key, 0.0, f.spec, now);
        self.glide.sweep();
        self.lift.sweep();
        view.zoom = f.zoom * 2f64.powf(z as f64);
        let (c, s) = ([f.center[0] + o[0] as f64, f.center[1] + o[1] as f64], view.scale());
        view.pan = [f.anchor[0] - c[0] * s, f.anchor[1] - c[1] * s];
        if o == [0.0, 0.0] && z == 0.0 {
            self.flight = None;
        }
    }

    /// 飞到框（点区域名、双击区域空地、点位置栏一段）：把它装进露出来的白板（`area` 屏幕矩形，聊天栏右边）。
    /// 就是开着的那块板时装下它里面的全部。
    pub fn fit(&mut self, frame: Id, view: &Viewport, c: &Cull, area: [f64; 4], now: f64, theme: &Theme) {
        if self.sheet == Some(frame) {
            return self.fit_all(view, c, area, now, theme);
        }
        let Some(&k) = c.spaces.at.get(&frame) else { return };
        if c.spaces.items[k].frame.is_none() {
            return;
        }
        let (center, size) = placed(c, k, self.sheet);
        let (inner, zoom) = fitted(size, view.dpr, area, theme);
        self.fly_to(view, center, zoom.clamp(theme.view.zoom_min, theme.view.zoom_max), inner, now, theme);
    }

    /// 点"首页"：装下当前空间的全部；还空着就回起始缩放、对准 `focus::home`。
    pub fn fit_all(&mut self, view: &Viewport, c: &Cull, area: [f64; 4], now: f64, theme: &Theme) {
        let space = self.sheet.and_then(|f| c.spaces.at.get(&f)).and_then(|&k| c.spaces.items[k].frame).unwrap_or(0);
        match contents(c, space, None) {
            Some(b) => self.fit_rect(view, b, area, now, theme),
            None => self.fly_to(view, crate::focus::home(&c.snap), theme.view.zoom_start, area, now, theme),
        }
    }

    /// 点位置栏里的区域名（主地图上的一整块区域）：装下它直接摆着的东西。
    pub fn fit_region(&mut self, region: Id, view: &Viewport, c: &Cull, area: [f64; 4], now: f64, theme: &Theme) {
        if let Some(b) = contents(c, 0, Some(region)) {
            self.fit_rect(view, b, area, now, theme);
        }
    }

    /// 飞到装下当前空间的一块矩形 [x0, y0, x1, y1]，放大不超过 [view] reading。
    fn fit_rect(&mut self, view: &Viewport, b: [f64; 4], area: [f64; 4], now: f64, theme: &Theme) {
        let (inner, zoom) = fitted([(b[2] - b[0]).max(1.0), (b[3] - b[1]).max(1.0)], view.dpr, area, theme);
        let zoom = zoom.min(theme.view.reading).max(theme.view.zoom_min);
        self.fly_to(view, [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], zoom, inner, now, theme);
    }

    /// 打开一块板（框实例）。在地图上的飞过去（`fit`）；不在的（演示板、收集盒里的板和它们里面的框）直接切到那块单独的板，
    /// 视口对准要看的东西，缩放到它占 `area` 短边的 `fill`（放大不超过 1 和原缩放）。板还空着就照原缩放对准原点。
    #[allow(clippy::too_many_arguments)]
    pub fn open(&mut self, frame: Id, fill: f64, area: [f64; 4], view: &mut Viewport, c: &Cull, now: f64, theme: &Theme) {
        let Some(sheet) = sheet_of(&c.snap, frame) else {
            self.close(view);
            return self.fit(frame, view, c, area, now, theme);
        };
        let Some(space) = c.spaces.at.get(&sheet).and_then(|&k| c.spaces.items[k].frame) else { return };
        self.switch(Some(sheet), view);
        let target = match c.spaces.at.get(&frame).filter(|_| frame != sheet) {
            Some(&k) => {
                let (p, s) = placed(c, k, self.sheet);
                Some([p[0] - s[0] / 2.0, p[1] - s[1] / 2.0, p[0] + s[0] / 2.0, p[1] + s[1] / 2.0])
            }
            None => contents(c, space, None),
        };
        let Some(b) = target else {
            view.center_on([0.0; 2]);
            return;
        };
        let zoom = (((area[2] - area[0]) / (b[2] - b[0])).min((area[3] - area[1]) / (b[3] - b[1])) * fill / view.dpr).min(view.zoom.max(1.0));
        look(view, zoom, [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], area);
    }

    /// 小窗直接把任意框（主地图上的区域、架子上的单张、演示板、读书白板）设成当前空间，并把里面的内容装进 `area`。
    pub fn open_here(&mut self, frame: Id, fill: f64, area: [f64; 4], view: &mut Viewport, c: &Cull) -> bool {
        let Some(space) = c.spaces.at.get(&frame).and_then(|&k| c.spaces.items[k].frame) else { return false };
        self.switch(Some(frame), view);
        let Some(b) = contents(c, space, None) else {
            view.center_on([0.0; 2]);
            return true;
        };
        let bw = (b[2] - b[0]).max(1.0);
        let bh = (b[3] - b[1]).max(1.0);
        let zoom = (((area[2] - area[0]) / bw).min((area[3] - area[1]) / bh) * fill / view.dpr).min(view.zoom.max(1.0));
        look(view, zoom, [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], area);
        true
    }

    /// 记下此刻的镜头。
    pub fn save(&self, view: &Viewport) -> Shot {
        Shot { sheet: self.sheet, under: self.under, pan: view.pan, zoom: view.zoom }
    }

    /// 回到记下的镜头。记下的那块单独的板没了（讲的时候删了、撤销了）就回地图、对准主白板。
    pub fn restore(&mut self, shot: &Shot, view: &mut Viewport, snap: &Snapshot) {
        self.cancel();
        if shot.sheet.is_none_or(|f| snap.instance(f).is_some()) {
            (self.sheet, self.under) = (shot.sheet, shot.under);
            (view.pan, view.zoom) = (shot.pan, shot.zoom);
        } else {
            self.home();
            view.center_on(crate::focus::home(snap));
        }
    }

    /// 返回栈弹栈飞回（design/map.md 第 5 节）：在同一张地图上时平滑飞回原视口；跨地图时直接切回那张地图并还原镜头。
    pub fn fly_shot(&mut self, shot: &Shot, view: &mut Viewport, snap: &Snapshot, now: f64, theme: &Theme) {
        if shot.map() == self.sheet && shot.map().is_none_or(|f| snap.instance(f).is_some()) {
            let full = [0.0, 0.0, view.size[0], view.size[1]];
            let anchor = middle(full);
            let s = (shot.zoom * view.dpr).max(1e-6);
            let center = [(anchor[0] - shot.pan[0]) / s, (anchor[1] - shot.pan[1]) / s];
            self.fly_to(view, center, shot.zoom, full, now, theme);
        } else {
            self.restore(shot, view, snap);
        }
    }

    /// 跳到实例 `inst`（缩放不小于读得清的 `zoom`，落在 `area` 正中）：在当前空间里就平滑飞过去；
    /// 要换空间（进另一块单独的板，或从单独的板回地图）先直接切过去，切到单独的板时不飞。
    #[allow(clippy::too_many_arguments)]
    pub fn jump_to(&mut self, inst: Id, zoom: f64, area: [f64; 4], view: &mut Viewport, c: &Cull, now: f64, theme: &Theme) {
        let Some(&k) = c.spaces.at.get(&inst) else { return };
        let sheet = sheet_of(&c.snap, inst);
        let switched = sheet != self.sheet;
        if switched {
            self.switch(sheet, view);
        }
        let (center, size) = placed(c, k, self.sheet);
        // 嵌在缩小了的框里时要放得更大才读得清。
        let rel = size[0] / c.spaces.items[k].size[0].max(1e-6);
        let reading = (zoom / rel.max(1e-6)).clamp(theme.view.zoom_min, theme.view.zoom_max);
        if switched && sheet.is_some() {
            look(view, reading, center, area);
        } else {
            self.fly_to(view, center, view.zoom.max(reading), area, now, theme);
        }
    }

    /// 小窗里直接对准实例 `inst`（不飞）：切到它所在的空间，卡落在 `area` 正中、缩放读得清（`zoom` 是下限，嵌在缩小了的框里时再放大）。
    /// 实例不在这份快照里返回 false。
    pub fn show(&mut self, inst: Id, zoom: f64, area: [f64; 4], view: &mut Viewport, c: &Cull, theme: &Theme) -> bool {
        let Some(&k) = c.spaces.at.get(&inst) else { return false };
        self.switch(sheet_of(&c.snap, inst), view);
        let (center, size) = placed(c, k, self.sheet);
        let rel = size[0] / c.spaces.items[k].size[0].max(1e-6);
        look(view, (zoom / rel.max(1e-6)).clamp(theme.view.zoom_min, theme.view.zoom_max), center, area);
        true
    }

    /// 飞到当前空间的点 center 落在 area（屏幕矩形）正中、缩放 zoom。远看时新建的卡要飞到读得清的大小（canvas.rs `create_at`），别的几种飞也都走这里。
    pub fn fly_to(&mut self, view: &Viewport, center: [f64; 2], zoom: f64, area: [f64; 4], now: f64, theme: &Theme) {
        self.zoom_goal = None;
        let spec: Transition = theme.transition("camera_fly");
        let anchor = middle(area);
        let c0 = view.to_world(anchor);
        self.flights += 1;
        let key = self.flights;
        self.glide.drive(key, [(c0[0] - center[0]) as f32, (c0[1] - center[1]) as f32], spec, now);
        self.lift.drive(key, (view.zoom / zoom).log2() as f32, spec, now);
        self.flight = Some(Flight { key, spec, center, zoom, anchor });
    }
}

/// `id` 要在哪块单独的板上看：最外层那一层不在地图上、而且是块板，就是它；否则在主地图上（None）。
pub fn sheet_of(snap: &Snapshot, id: Id) -> Option<Id> {
    let top = ancestors(snap, id).last()?;
    let board = snap.nodes.get(&top.node).is_some_and(kb_domain::board::is_board) || snap.instances.iter().any(|i| i.parent == Some(top.id));
    (board && !kb_domain::board::on_map(snap, top)).then_some(top.id)
}

/// 第 k 项在当前空间（`here`）里的中心和大小。
pub fn placed(c: &Cull, k: usize, here: Option<Id>) -> ([f64; 2], [f64; 2]) {
    let sp = &c.spaces;
    let cur = here.and_then(|f| sp.at.get(&f)).and_then(|&k| sp.items[k].frame).unwrap_or(0);
    (sp.pos_in(&c.snap, k, cur), sp.items[k].size.map(|v| v * sp.scale_of(sp.items[k].space) / sp.scale_of(cur)))
}

/// 一个空间直接摆着的东西合起来的外框（空间自己的坐标）；region：只算这块区域的。
fn contents(c: &Cull, space: usize, region: Option<Id>) -> Option<[f64; 4]> {
    let mine = |k: &&usize| region.is_none_or(|r| c.snap.instances[c.spaces.items[**k].inst].region == r);
    let rects = c.spaces.spaces[space].children.iter().filter(mine).map(|&k| {
        let (p, h) = (c.snap.instances[c.spaces.items[k].inst].pos, c.spaces.items[k].size.map(|v| v / 2.0));
        [p[0] - h[0], p[1] - h[1], p[0] + h[0], p[1] + h[1]]
    });
    rects.reduce(|a, r| [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[2]), a[3].max(r[3])])
}

/// 大小为 size 的东西装进 area：（留白 [camera] fill 之后的那块屏幕矩形，装下它的缩放）。
fn fitted(size: [f64; 2], d: f64, area: [f64; 4], theme: &Theme) -> ([f64; 4], f64) {
    let [top, bottom, side] = theme.camera.fill.map(f64::from);
    let inner = [area[0] + side * d, area[1] + top * d, area[2] - side * d, area[3] - bottom * d];
    (inner, ((inner[2] - inner[0]) / size[0]).min((inner[3] - inner[1]) / size[1]) / d)
}

fn middle(area: [f64; 4]) -> [f64; 2] {
    [(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0]
}

/// 不飞，直接摆好：当前空间的点 center 落在 area 正中。
fn look(view: &mut Viewport, zoom: f64, center: [f64; 2], area: [f64; 4]) {
    view.zoom = zoom;
    let (s, a) = (view.scale(), middle(area));
    view.pan = [a[0] - center[0] * s, a[1] - center[1] * s];
}
