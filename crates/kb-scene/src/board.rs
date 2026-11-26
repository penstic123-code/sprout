//! 白板这一帧：快照 + 视口 + 主题 → 绘制清单。
//! 每个画出来的节点每帧算出"目标样式"（级别、类型、区域、悬停……合并出来的），交给 kb-motion 过渡；
//! 级别切换、悬停、换主题都只是目标变了，没有各自的动画代码（design/visual.md）。
//! 画什么由 walk.rs 一次遍历挑出（design/recursive-expand.md）：框在屏幕上够大就摊开、一层层往里，总数不超过 `[frame] budget`。
//! 每一层按自己的有效缩放（缩放 × 累积比例）定级别；远看三档按正文的屏上像素（lod.rs `far`）：
//! 中间档每张卡只剩面 + 居中标题（glance.rs），地图档每个框收成一叠（cover.rs）、里面的卡不挑。和数据量成正比的（建 R 树、合并连线、解析内容）都在后台缓存里（cull.rs）：
//! `Board::new` 当场重建（离屏截图），`background` 之后交给调用方在后台线程上跑（`take_job` / `install`），
//! 没做好之前照旧画上一份缓存和它的快照。

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use kb_domain::{Bend, Id, Relation, RelationKind, RelationStatus, Snapshot, Status};
use kb_motion::Motion;
use kb_theme::{EdgeStyle, Lod, NodeStyle, Theme};

use crate::{
    anchor::{self, Anchors},
    budget::{self, Candidate},
    components::{self, BuildCx, Hit},
    cull::{Cull, Job, Key},
    draw::{DrawList, Point, Prim, Rect, centre},
    edge::{self, End},
    edge_hit::{self, EdgeLine},
    cover,
    frame::{self, Pivot},
    glance, hit, ink, marks,
    lift::{Kind, Lift, Lifted},
    lod::{self, Far},
    looks::Looks,
    node::NodeView,
    painter::Painter,
    paper,
    proposal, route,
    sheet,
    space::{Config, Open, Shown, style_of},
    walk::{self, Pick, Walk},
    tree_lines,
    ui::{EditBox, Ui},
    viewport::Viewport,
};

pub struct Board {
    /// 当前空间第一层的级别（编辑卡片等界面逻辑问它）。
    lod: Lod,
    /// 远看三档（lod.rs `far`，带回差要上一帧的）。
    far: Far,
    hovered: Option<Id>,
    motion: Motion<NodeStyle>,
    /// 聚焦时每个实例相对它在当前空间位置的偏移（当前空间单位），走 kb-motion，进出聚焦都是平滑移动。
    shift: Motion<[f32; 2]>,
    /// 这一帧画什么（walk.rs）：展开集合、各框级别、展开进度跨帧记在里面。
    walk: Walk,
    /// 上一帧挑出来的个数（picks、展开的框），bench 报。
    counts: (usize, usize),
    /// 这一帧画出来的实例（按 `SpaceView::items` 下标）：连线端点、跟卡笔迹查它。touched 记写过的下标，下一帧只清这些。
    drawn: Vec<Option<End>>,
    touched: Vec<usize>,
    /// 上一帧每个实例画在哪（命中检测用）。
    index: hit::Index,
    /// 上一帧每张画了页脚"⋯"的卡的命中框（node.rs `more_rect`）。
    mores: Vec<(Id, Rect)>,
    /// 笔迹（含空间索引）。
    ink: ink::Layer,
    /// 展开的框的表：每帧复用，不重新分配。
    opened: Vec<Open>,
    /// 这一组展开状态下要画的线（lift.rs）：展开集合变了才重算。
    lift: Lift,
    /// 上一帧画出来的建议线（悬停出确认 / 拒绝按钮用）。
    edge_lines: edge_hit::Lines,
    /// 上一帧悬停的那张卡的连接点（只在卡片级、不聚焦时有）：按在点上就是开始拖线。
    anchors: Option<Anchors>,
    /// 上一帧圈出来的提议框（提议的 key、屏幕矩形）：确认 / 拒绝按钮放在上面。
    proposals: Vec<((Id, usize), Rect)>,
    /// 上一帧组件里引用了卡的地方（屏幕矩形 + 节点 id）：点关系白板里的节点聚焦那张卡用。
    /// 这一帧画出来的组件里点得到、放得下的地方（后报的在上面）。
    pills: Vec<(Rect, Hit)>,
    /// 组件标题行的翻页钮（矩形、哪个组件、翻到哪）：组件的 hits 不带组件 id，这里在循环里补上。
    navs: Vec<(Rect, Id, kb_domain::view::Nav)>,
    /// 后台缓存（cull.rs）和它的快照：画的就是这份。
    cull: Option<Arc<Cull>>,
    /// 最近要过的缓存键：和它一样就不再要。
    asked: Option<Key>,
    /// 后台模式下等调用方拿走的重建。
    job: Option<Job>,
    /// false：重建当场做（离屏截图要一帧就是完整画面）；true：交给调用方的后台线程。
    background: bool,
    /// 送给后台重建用的主题（换主题时复制一份）。
    theme: Option<Arc<Theme>>,
    /// 设置 `[space]`（打开知识库时读一次）。
    config: Config,
    /// 上一帧聚焦的是哪一圈（成员的指纹）：变了的这一帧样式按 [motion] focus 过渡。
    focus_key: Option<u64>,
    /// 最近一次聚焦的那一圈（实例 id）：退出后它们还在回位。
    ring: HashSet<Id>,
    /// 这一圈成员的大小跟着过渡（框里展开的子项缩着画，拉到当前空间里是原大小；回位时反过来）。
    grow: Motion<f32>,
    /// 上一帧所有临时位置、大小的过渡都走完了：这一帧屏外的成员不用画、不用问 kb-motion。
    settled: bool,
    /// 临时位置里的这一圈在当前缓存里的下标和目标位置（聚焦换了、缓存重建才重算，每帧只扫这张表）。
    /// 退出聚焦后还留着上一圈，直到回位走完：成员从临时位置滑回去，不在退出那一帧当场消失。
    pulled: Pulled,
    /// 目标样式的缓存（looks.rs），跨帧留着；键 =（主题版本、后台缓存的 key），变了才清。
    looks: Looks,
    looks_key: Option<(u64, Key)>,
    /// 缓存里的预览是哪一份（`Preview::serial`，0 = 没有）。
    preview_serial: u64,
    /// 每个空间目录卡上的封面照（框里第一张图的 src，没有是 None）：画到这张目录卡时才找一次，和样式缓存同一把钥匙、一起清。
    covers: HashMap<usize, Option<Arc<str>>>,
}

/// 临时位置里的成员：（缓存里的下标、目标位置）和下标的集合。
/// key =（聚焦序号，缓存的 key）；回位中序号是 None，成员取上一圈（`ring`），目标位置用不上。
#[derive(Default)]
struct Pulled {
    key: Option<(Option<u64>, Key)>,
    items: Vec<(usize, [f64; 2])>,
    set: HashSet<usize>,
}

pub struct Frame {
    pub list: DrawList,
    /// 正在编辑的卡片这一帧的位置（它在视野外就没有）。
    pub edit: Option<EditBox>,
    /// 还有过渡在跑：调用方继续请求重绘；否则静止不刷新。
    pub animating: bool,
    /// 有个展开的框盖满了视口：界面该进到这个框里（换坐标系，画面不跳）。
    pub enter: Option<Id>,
    /// 当前框缩到放得下以下：界面该退到上一层。
    pub exit: bool,
}

impl Board {
    pub fn new(config: Config) -> Self {
        Self {
            // 第一帧按视口的缩放重定（lod::level 带回差，从标签级起算）。
            lod: Lod::Label,
            far: Far::Near,
            hovered: None,
            motion: Motion::default(),
            shift: Motion::default(),
            walk: Walk::default(),
            counts: (0, 0),
            drawn: Vec::new(),
            touched: Vec::new(),
            index: hit::Index::default(),
            mores: Vec::new(),
            edge_lines: edge_hit::Lines::default(),
            anchors: None,
            proposals: Vec::new(),
            pills: Vec::new(),
            navs: Vec::new(),
            ink: ink::Layer::default(),
            opened: Vec::new(),
            lift: Lift::default(),
            focus_key: None,
            ring: HashSet::new(),
            grow: Motion::default(),
            settled: true,
            pulled: Pulled::default(),
            looks: Looks::default(),
            looks_key: None,
            preview_serial: 0,
            covers: HashMap::new(),
            cull: None,
            asked: None,
            job: None,
            background: false,
            theme: None,
            config,
        }
    }

    /// 缓存重建交给调用方的后台线程：每帧后取 `take_job` 去跑，做好了 `install`。
    pub fn background(mut self) -> Self {
        self.background = true;
        self
    }

    /// 要后台跑的重建（后台模式下）。
    pub fn take_job(&mut self) -> Option<Job> {
        self.job.take()
    }

    /// 换上后台做好的缓存；返回换下来的旧缓存（调用方送回后台线程去释放）。
    pub fn install(&mut self, cull: Arc<Cull>) -> Option<Arc<Cull>> {
        self.cull.replace(cull)
    }

    /// 正在画的快照版本（缓存还没做好时是 None）。
    pub fn rev(&self) -> Option<u64> {
        self.cull.as_ref().map(|c| c.snap.rev)
    }

    pub fn lod(&self) -> Lod {
        self.lod
    }

    /// 上一帧挑出来画的个数和展开的框数（bench 报，design/recursive-expand.md「性能」）。
    pub fn counts(&self) -> (usize, usize) {
        self.counts
    }

    /// 正在画的那份缓存（快照和嵌套空间下标一致；还没做好时是 None）：用空间下标的地方只收它，不把快照和下标分开传。
    pub fn drawn(&self) -> Option<&Cull> {
        self.cull.as_deref()
    }

    /// 这个实例是不是框（里面装着别的卡），按正在画的缓存答（`SpaceView::at` 按 id 查，不扫全部实例）；缓存里没有就不是。
    pub fn is_frame(&self, id: Id) -> bool {
        self.drawn().and_then(|c| c.spaces.at.get(&id).map(|&k| c.spaces.items[k].frame.is_some())).unwrap_or(false)
    }

    /// 这张卡页脚"⋯"的命中框（上一帧）。
    pub fn more_rect(&self, id: Id) -> Option<Rect> {
        self.mores.iter().find(|(i, _)| *i == id).map(|(_, r)| *r)
    }

    /// 屏幕点落在最上面那张卡的页脚"⋯"上：那张卡的实例 id。
    pub fn more_at(&self, p: Point) -> Option<Id> {
        let top = self.index.top(p)?;
        self.mores.iter().find(|(id, r)| *id == top && hit::inside(p, r)).map(|(id, _)| *id)
    }

    /// 上一帧的命中表（区域名、框选、对齐吸附用，hit.rs）。
    pub fn index(&self) -> &hit::Index {
        &self.index
    }

    /// 屏幕点下最上面的实例（按上一帧画的位置）。
    pub fn top(&self, p: Point) -> Option<Id> {
        self.index.top(p)
    }

    /// 上一帧悬停那张卡的连接点。
    pub fn anchors(&self) -> Option<&Anchors> {
        self.anchors.as_ref()
    }

    /// 屏幕点落在悬停那张卡的某个连接点上：（那张卡的实例 id，连接点）。
    pub fn anchor_at(&self, p: Point) -> Option<(Id, Point)> {
        let a = self.anchors()?;
        Some((a.inst, a.at(p)?))
    }

    /// 组件上一帧报的全部落点（屏幕像素）：表格格子的输入框按它找位置。
    pub fn pills(&self) -> &[(Rect, Hit)] {
        &self.pills
    }

    /// 屏幕点下组件里最上面那处（按上一帧画的位置，后画的在上面）。
    pub fn hit_at(&self, p: Point) -> Option<&Hit> {
        self.hits_at(p).next()
    }

    /// 屏幕点下哪个组件的翻页钮（日历、时间线的上一页 / 下一页 / 今天）。
    pub fn nav_at(&self, p: Point) -> Option<(Id, kb_domain::view::Nav)> {
        self.navs.iter().find(|(r, ..)| p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]).map(|&(_, id, n)| (id, n))
    }

    /// 屏幕点下组件里引用的那张卡的节点 id（最上面那处是卡时）。
    pub fn pill_at(&self, p: Point) -> Option<Id> {
        match self.hit_at(p) {
            Some(Hit::Card(id)) => Some(*id),
            _ => None,
        }
    }

    /// 屏幕点下组件里引用的那张卡和它画出来的矩形（拖视图里的行要知道按在卡的哪里）。
    pub fn pill_rect_at(&self, p: Point) -> Option<(Rect, Id)> {
        match self.hits_rect_at(p).next() {
            Some((r, Hit::Card(id))) => Some((*r, *id)),
            _ => None,
        }
    }

    /// 拖着卡在屏幕点松手要写的属性（规则在 `components::drop_in`）。
    pub fn drop_at(&self, p: Point) -> Option<Vec<(String, String)>> {
        components::drop_in(&self.pills, p)
    }

    /// 拖着卡在屏幕点松手要挂到哪张卡下面（规则在 `components::parent_in`）。
    pub fn parent_at(&self, p: Point) -> Option<Id> {
        components::parent_in(&self.pills, p)
    }

    fn hits_at(&self, p: Point) -> impl Iterator<Item = &Hit> {
        self.hits_rect_at(p).map(|(_, h)| h)
    }

    fn hits_rect_at(&self, p: Point) -> impl Iterator<Item = &(Rect, Hit)> {
        components::hits_at(&self.pills, p)
    }

    /// 屏幕点附近的线（按上一帧画的位置）。
    pub fn edge_at(&self, p: Point) -> Option<&EdgeLine> {
        self.edge_lines.near(p)
    }

    /// 屏幕点按在哪条线的弯线把手上（按上一帧画的位置）。
    pub fn handle_at(&self, p: Point) -> Option<&EdgeLine> {
        self.edge_lines.handle_at(p)
    }

    /// 一条画出来的线对应的关系（类型、批注、状态）。
    pub fn relation(&self, line: &EdgeLine) -> &Relation {
        self.edge_lines.relation(line)
    }

    /// 上一帧画出来的全部线（截图找位置用）。
    pub fn edge_lines(&self) -> &[EdgeLine] {
        &self.edge_lines.lines
    }

    /// 上一帧圈出来的提议框（按钮用）。
    pub fn proposal_frames(&self) -> &[((Id, usize), Rect)] {
        &self.proposals
    }

    /// 世界点附近的笔迹（橡皮擦）。
    pub fn strokes_near(&self, p: [f64; 2], r: f64) -> Vec<Id> {
        self.ink.near(p, r)
    }

    /// 和屏幕框重叠的实例。
    pub fn within(&self, r: Rect) -> Vec<Id> {
        self.index.within(r)
    }

    /// 这些实例上一帧画出来合起来占的屏幕框（选区上的调色盘跟着它走）。
    pub fn bounds(&self, ids: &std::collections::HashSet<Id>) -> Option<Rect> {
        self.index.bounds(ids)
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.motion.reduced = on;
        self.shift.reduced = on;
        self.grow.reduced = on;
        self.walk.unfold.reduced = on;
    }

    /// here：当前空间（框的实例 id；None = 根空间），唯一来源是界面的相机路径（design/space-build.md「相机和路径」）。
    /// ui：界面的临时状态（悬停、选中、拖动预览、框选、编辑）。now：秒。
    /// snap 是最新的快照：缓存按它重建，做好之前画的是缓存里那份。
    pub fn frame(&mut self, snap: &Arc<Snapshot>, view: &Viewport, here: Option<Id>, theme: &Theme, ui: &Ui, now: f64) -> Frame {
        let level = lod::level(view.zoom, &theme.lod, self.lod);
        let lod_changed = level != self.lod;
        self.lod = level;
        // 拖线时终点那张卡也算悬停；鼠标在悬停那张卡的连接点上（一半在卡外）时仍算悬停它，不然点一出现就消失。
        let probe = ui.cursor.or(ui.link.map(|l| l.to));
        let hovered = probe.and_then(|p| self.index.top(p).or_else(|| self.anchors.as_ref().filter(|a| a.at(p).is_some()).map(|a| a.inst)));
        let hover_changed = [self.hovered, hovered];
        self.hovered = hovered;
        let focus_key = ui.focus.map(|f| f.serial);
        let focus_changed = focus_key != self.focus_key;
        self.focus_key = focus_key;
        if focus_changed && let Some(f) = ui.focus {
            self.ring = f.at.keys().copied().collect();
        }
        let want = (theme.version, snap.rev);
        if self.cull.as_ref().map(|c| c.key) != Some(want) && self.asked != Some(want) {
            let theme_arc = match &self.theme {
                Some(t) if t.version == theme.version => t.clone(),
                _ => self.theme.insert(Arc::new(theme.clone())).clone(),
            };
            let job = Job { key: want, snap: snap.clone(), theme: theme_arc, config: self.config };
            self.asked = Some(want);
            if self.background {
                self.job = Some(job);
            } else {
                self.cull = Some(Arc::new(job.run()));
            }
        }
        let waiting = self.cull.as_ref().map(|c| c.key) != self.asked;
        let (zoom, dpr) = (view.zoom, view.dpr as f32);
        let screen = [0.0, 0.0, view.size[0] as f32, view.size[1] as f32];
        let mut items = Vec::new();
        let origin = view.to_screen([0.0, 0.0]).map(|v| v as f32);
        paper::paint(&mut items, &theme.global.texture, screen, origin, zoom as f32, dpr);
        let paper_len = items.len();
        // 第一份缓存还没做好（刚打开）：先只画纸。
        let Some(cull) = self.cull.clone() else {
            return Frame { list: DrawList { background: theme.global.background.0, items }, edit: None, animating: true, enter: None, exit: false };
        };
        let (snap, basis, sp) = (&*cull.snap, &*cull.basis, &cull.spaces);
        // 当前框没了（删掉、合并、撤销）：报退出，界面退回上一层；这一帧先画根空间。
        let found = here.map(|id| sp.at.get(&id).and_then(|&k| sp.items[k].frame));
        let lost = found == Some(None);
        let cur = found.flatten().unwrap_or(0);
        let scale = sp.config.geometry.scale;
        let fr = &theme.frame;
        // 远看三档按当前空间里卡片正文的屏上像素（逻辑像素）定，整块白板同一档（样张也是一起切）：框里的卡和散卡同一个大小
        // （设置 [space] scale = 1），不用逐张判。
        let far = lod::far(sp.body as f64 * zoom, &theme.lod, self.far);
        self.far = far;
        // 纸的尺寸单位（样式单位 → 屏幕像素）：跟着缩放，但不小于进地图档（[lod] map）那一点的值——远看的纸、纸叠的纸边和影子
        // 冻在那一刻，再远也不会细到看不见。
        let frozen = theme.lod.map / sp.body * dpr;
        let unit_of = |k: f64| ((zoom * k) as f32 * dpr).max(frozen);

        // ── 第一步：挑出这一帧要画的（只和看得见的成正比）。
        let focus = ui.focus.map(|f| &f.at);
        // 过渡还在走（或这一帧刚换聚焦）：这一圈都要画、都要问 kb-motion。
        let busy = focus_changed || !self.settled;
        // 聚焦时拉的是聚焦的这一圈；退出后回位没走完，仍拉上一圈（按当前空间的位置画，过渡把它们从临时位置带回来）。
        let want = match ui.focus {
            Some(f) => Some((Some(f.serial), cull.key)),
            None if busy => Some((None, cull.key)),
            None => None,
        };
        if self.pulled.key != want {
            let mut items: Vec<_> = match focus {
                Some(f) => f.iter().filter_map(|(id, &t)| sp.at.get(id).map(|&k| (k, t))).collect(),
                None if want.is_some() => self.ring.iter().filter_map(|id| sp.at.get(id)).map(|&k| (k, [0.0, 0.0])).collect(),
                None => Vec::new(),
            };
            // focus / ring 是 HashMap / HashSet：按下标排定，这一圈叠在一起时谁压谁才不会每次运行都变。
            items.sort_unstable_by_key(|&(k, _)| k);
            self.pulled = Pulled { key: want, set: items.iter().map(|&(k, _)| k).collect(), items };
        }
        let pulled = std::mem::take(&mut self.pulled);
        let pad = sp.config.geometry.slot[0].max(sp.config.geometry.slot[1]);
        let (lo, hi) = (view.to_world([0.0, 0.0]), view.to_world(view.size));
        let mut picks = Vec::new();
        let mut opened = std::mem::take(&mut self.opened);
        let input = walk::Input { sp, snap, cur, view, theme, level, map: far == Far::Map, now, skip: &pulled.set, drag: ui.drag };
        self.walk.run(&input, &mut picks, &mut opened);
        self.counts = (picks.len(), opened.len());
        // 聚焦：这一圈都拉到当前空间里画（位置是当前空间的坐标），不管它原来收在哪一层。
        // 过渡还在走（或这一帧刚换）时全部都画；走完了，目标位置在视口外的成员不用管（画不到、也不再动）。
        // 聚焦时按原大小画；回位时按它在原来那一层的大小（框里的缩着），大小的过渡从原大小缩回去。
        let natural = |k: usize| sp.scale_of(sp.items[k].space) / sp.scale_of(cur);
        let inside = |t: [f64; 2]| t[0] >= lo[0] - pad && t[0] <= hi[0] + pad && t[1] >= lo[1] - pad && t[1] <= hi[1] + pad;
        for &(k, t) in &pulled.items {
            if busy || inside(t) {
                let size = if focus.is_some() { 1.0 } else { natural(k) };
                picks.push(Pick { item: k, at: sp.pos_in(snap, k, cur), k: size, alpha: 1.0, lvl: level, small: false });
            }
        }
        // 聚焦进出时这一圈平滑移到临时位置 / 回位（位置和大小各一条过渡）；走完且不聚焦时不逐个问 kb-motion。
        // 这一帧刚换的，没有轨道的成员从原来的位置、大小出发（kb-motion 的新轨道否则直接到目标）。
        let shift_spec = theme.transition("focus");
        if focus.is_some() || busy {
            for p in &mut picks {
                let id = snap.instances[sp.items[p.item].inst].id;
                if !self.ring.contains(&id) {
                    continue;
                }
                let target = focus.and_then(|f| f.get(&id)).map_or([0.0, 0.0], |t| [(t[0] - p.at[0]) as f32, (t[1] - p.at[1]) as f32]);
                let (seed, k) = (id.seed(), p.k as f32);
                let (s, k) = if focus_changed {
                    (self.shift.drive_from(seed, [0.0, 0.0], target, shift_spec, now), self.grow.drive_from(seed, if focus.is_some() { natural(p.item) as f32 } else { 1.0 }, k, shift_spec, now))
                } else {
                    (self.shift.drive(seed, target, shift_spec, now), self.grow.drive(seed, k, shift_spec, now))
                };
                p.at = [p.at[0] + s[0] as f64, p.at[1] + s[1] as f64];
                p.k = k as f64;
            }
        }

        // ── 第二步：画。顺序：纸 | 展开的框底 | 连线 | 卡、收起的框、纸形 | 框的名字 | 悬停的那张。
        let mut bodies = Vec::new();
        let mut tabs = Vec::new();
        // 索引卡上的子项标题：frame.rs 只为写得下的那几行来取（展开的框不列子项）。
        let title_of = |c: usize| snap.nodes[&sp.items[c].node].title.as_str();
        let no_title = |_: usize| "";
        let mut top = Vec::new();
        let mut rects: Vec<(Id, Rect)> = Vec::new();
        let mut mores: Vec<(Id, Rect)> = Vec::new();
        // 展开的区域的名字那一行（点区域名选中 / 飞过去，hit.rs）。
        let mut names: Vec<(Id, Rect)> = Vec::new();
        let mut drawn = std::mem::take(&mut self.drawn);
        for k in self.touched.drain(..) {
            if let Some(e) = drawn.get_mut(k) {
                *e = None;
            }
        }
        drawn.resize(sp.items.len(), None);
        let touched = &mut self.touched;
        // 同一项可能画两回（正在收起的框：框底和叠纸各一回）：touched 只记一次，连线从它找、不重复。
        let mut mark = |drawn: &mut Vec<Option<End>>, k: usize, e: End| {
            if drawn[k].replace(e).is_none() {
                touched.push(k);
            }
        };
        let mut edit = None;
        let to_rect = |at: [f64; 2], size: [f64; 2]| {
            let (a, b) = (view.to_screen([at[0] - size[0] / 2.0, at[1] - size[1] / 2.0]), view.to_screen([at[0] + size[0] / 2.0, at[1] + size[1] / 2.0]));
            [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32]
        };
        let tint_of = |space: usize| sp.spaces[space].tint.as_deref();
        let mut enter = None;
        // 样式缓存只认这一份主题和这一份后台缓存（区域覆盖、树配色来自它）。框的样子也在里面。
        let serial = ui.preview.map_or(0, |p| p.serial);
        if self.looks_key != Some((theme.version, cull.key)) || self.preview_serial != serial {
            self.looks.clear();
            self.looks.preview = ui.preview.map(|p| p.patches.clone()).unwrap_or_default();
            self.covers.clear();
            self.looks_key = Some((theme.version, cull.key));
            self.preview_serial = serial;
        }
        let looks = &mut self.looks;
        let covers = &mut self.covers;
        for (o, &q) in opened.iter().zip(self.walk.body()) {
            let (c, xf) = (o.item, &o.xf);
            let item = &sp.items[c];
            let inst = &snap.instances[item.inst];
            // 框的中心和大小在外面那一层：外层的比例（不含它自己的展开插值）。
            let k = o.parent.map_or(1.0, |q| opened[q].xf.size);
            let at = xf.map(sp.spaces[o.space].origin);
            let rect = to_rect(at, item.size.map(|v| v * k));
            let p = xf.alpha;
            let space = item.frame.expect("展开的是框");
            let paper = &sp.papers[item.paper as usize];
            let look = looks.frame(theme, basis, inst);
            let mut pv = Pivot { rect, look, name: &snap.nodes[&item.node].title, tint: tint_of(space), paper, entries: &[], count: sp.spaces[space].children.len(), title: &no_title, cover: None, small: false, unit: unit_of(k), opacity: p * q, dpr, seed: inst.id.seed() };
            // 框身：摊开的框底和微缩的纸按 walk.rs 的进度交叉淡入淡出；名字两档在同一处，照总进度画一回。
            // 微缩的纸就是目录卡那张纸：不跟着"露出里面"的进度淡（只按外层），目录卡和微缩之间纸一直在，只换纸上的东西；
            // 两张半透明的纸叠着会透出底下的影子、发灰。
            if q > 0.0 {
                frame::open(&mut bodies, &pv, theme);
            }
            if q < 1.0 {
                pv.opacity = o.parent.map_or(1.0, |i| opened[i].xf.alpha) * (1.0 - q);
                frame::peek(&mut bodies, &pv, theme);
            }
            pv.opacity = p;
            names.push((inst.id, frame::tab(&mut tabs, &pv, theme)));
            rects.push((inst.id, rect));
            mark(&mut drawn, c, End { at: centre(rect), rect, opacity: p });
            // 当前空间里直接展开的框盖满视口、短边够大：报进入（再往里的框等进去以后成了第一层再说）。
            let k = ((rect[2] - rect[0]) / screen[2]).min((rect[3] - rect[1]) / screen[3]);
            if o.parent.is_none() && xf.alpha >= 1.0 && rect[0] <= 0.0 && rect[1] <= 0.0 && rect[2] >= screen[2] && rect[3] >= screen[3] && k >= fr.enter {
                enter = Some(inst.id);
            }
        }
        let faded_k = theme.state.get("faded").and_then(|s| s.opacity).unwrap_or(1.0);
        for p in &picks {
            let item = &sp.items[p.item];
            let inst = &snap.instances[item.inst];
            let faded = focus.is_some_and(|f| !f.contains_key(&inst.id));
            let fade = if faded { faded_k } else { 1.0 };
            // 收起的框：叠纸盖满框的位置。
            if let Some(space) = item.frame {
                let node = &snap.nodes[&item.node];
                let rect = to_rect(p.at, item.size.map(|v| v * p.k));
                if !overlaps(rect, screen) {
                    continue;
                }
                let paper = &sp.papers[item.paper as usize];
                let look = looks.frame(theme, basis, inst);
                let children = &sp.spaces[space].children;
                let cover = covers.entry(space).or_insert_with(|| children.iter().find_map(|&c| basis.contents.get(&sp.items[c].node)?.image_src.clone())).as_ref();
                let pv = Pivot { rect, look, name: &node.title, tint: tint_of(space), paper, entries: children, count: children.len(), title: &title_of, cover, small: p.small, unit: unit_of(p.k), opacity: p.alpha * fade, dpr, seed: inst.id.seed() };
                // 正在目录卡和微缩之间过渡的框，纸已经由上面展开的那一段画了（drawn 里有它）：这里只写目录，不再叠一张半透明的纸。
                let out = if hovered == Some(inst.id) { &mut top } else { &mut items };
                if far == Far::Map {
                    cover::stack(out, &pv, theme);
                } else if drawn[p.item].is_some() {
                    frame::index_card(out, &pv, theme);
                } else {
                    frame::closed(out, &pv, theme);
                }
                if !faded {
                    rects.push((inst.id, rect));
                }
                mark(&mut drawn, p.item, End { at: centre(rect), rect, opacity: p.alpha });
                continue;
            }
            // 中间档、地图档（[lod] middle / map）不走皮肤：同一张纸，纸上只剩一样认路的东西（glance.rs）。
            if far != Far::Near {
                let paper = &sp.papers[item.paper as usize];
                let rect = to_rect(p.at, inst.size.unwrap_or(paper.size.map(|v| (v * paper.scale) as f64)).map(|v| v * p.k));
                // 底色全透明就是没有纸（自由文字 bare，同 sheet::paint）：远看整个不画、不占命中。
                if paper.fill.0[3] <= 0.0 || !overlaps(rect, screen) {
                    continue;
                }
                if !faded {
                    rects.push((inst.id, rect));
                }
                mark(&mut drawn, p.item, End { at: centre(rect), rect, opacity: p.alpha });
                // 短边屏上不到 [lod] flat（逻辑像素）：只剩一块平涂的直角面。影、棱、圆角（不到一像素）、字、图在这么小时分辨不出，
                // 一屏几千张时却是开销的大头；这里不查节点、不查皮肤，一张卡一个填充，渲染器再把连着的同色直角填充并成一条路径（restyle-v3.md 2.11）。
                if (rect[2] - rect[0]).min(rect[3] - rect[1]) < theme.lod.flat * dpr {
                    items.push(Prim::Fill { rect, radius: 0.0, corner: 1.0, color: sheet::fade(paper.fill, p.alpha * fade) });
                    continue;
                }
                let node = &snap.nodes[&item.node];
                let content = &basis.contents[&node.id];
                // 皮肤写了 far_image 的（照片）远看只剩照片：只有带图的卡才去查皮肤（样式缓存里有），其余的不合并样式。
                let image = content.image_src.as_ref().filter(|_| looks.get(theme, Lod::Label, basis, inst, node, [false, false, faded]).1.far_image);
                // 没有标题的卡（引文）写正文第一行：中间档不留空白的纸（样张同）。
                let title = (far == Far::Middle).then(|| if content.title.is_empty() { content.body.lines().next().unwrap_or("") } else { content.title.as_str() });
                let mut pen = Painter {
                    out: &mut items,
                    k: unit_of(p.k),
                    dpr,
                    pencil: &theme.pencil,
                    seed: inst.id.seed(),
                    opacity: p.alpha * fade,
                    anchor: centre(rect),
                    font: &theme.global.font,
                    font_mono: &theme.global.font_mono,
                    doodles: &theme.doodle,
                    corner_min: theme.lod.corner * dpr,
                    dry: false,
                };
                glance::paint(&mut pen, rect, paper, image, title, &theme.lod);
                continue;
            }
            // 屏外的先不查样式（按卡的尺寸留一圈边）。
            let half = [item.size[0].max(sp.papers[item.paper as usize].size[0] as f64), item.size[1].max(sp.papers[item.paper as usize].size[1] as f64)];
            if !overlaps(to_rect(p.at, [half[0] * p.k + 2.0 * pad, half[1] * p.k + 2.0 * pad]), screen) {
                continue;
            }
            let node = &snap.nodes[&item.node];
            let eff = zoom * p.k;
            let lvl = p.lvl;
            let hover = hovered == Some(inst.id);
            let flags = [hover, ui.selected.contains(&inst.id), faded];
            let card = (lvl == Lod::Label).then(|| looks.get(theme, Lod::Card, basis, inst, node, flags).0);
            let (mut target, skin, _) = looks.get(theme, lvl, basis, inst, node, flags);
            if let Some(card) = &card {
                same_paper(&mut target, card);
            }
            // 实例写了尺寸（放进来的照片按比例、自由文字按字、四角缩放）就按它画，否则是皮肤的大小。
            if let Some(z) = inst.size {
                target.size = z.map(|v| v as f32);
            }
            // 正在改大小的那张按预览尺寸画（正文跟着重排），松手、快照回来前也是。
            if let Some((_, z)) = ui.size.filter(|(id, _)| *id == inst.id) {
                target.size = z.map(|v| v as f32);
            }
            let center = view.to_screen(p.at).map(|v| v as f32);
            let mut nv = NodeView {
                style: &target,
                skin,
                center,
                zoom: eff as f32,
                dpr,
                content: &basis.contents[&node.id],
                kind_name: theme.kind_name(&node.kind),
                sound: ui.sound.of(&basis.contents[&node.id]),
                wave: &theme.wave,
                font: &theme.global.font,
                font_mono: &theme.global.font_mono,
                pencil: &theme.pencil,
                doodles: &theme.doodle,
                corner_min: theme.lod.corner * dpr,
                seed: inst.id.seed(),
                editing: ui.editing == Some(inst.id),
            };
            // 按目标样式落在屏外的不过渡、不画（kb-motion 在 sweep 时丢掉它，回到画面直接是目标值）。
            if !overlaps(nv.rect(), screen) {
                continue;
            }
            let cause = if lod_changed {
                "lod"
            } else if focus_changed {
                "focus"
            } else if hover_changed.contains(&Some(inst.id)) {
                "hover"
            } else {
                "default"
            };
            let mut style = self.motion.drive(inst.id.seed(), target, theme.transition(cause), now);
            style.opacity *= p.alpha;
            nv.style = &style;
            let rect = nv.rect();
            if nv.editing {
                edit = Some(nv.edit_box());
            }
            // 悬停的、选中的卡画在最上层（按过的卡到最上层，ui-redesign.md「白板编辑规矩」移动）。聚焦看拿起来的那张不画、命中框照记。
            if ui.hidden != Some(inst.id) {
                nv.paint(if hover || flags[1] { &mut top } else { &mut items });
            }
            if !faded {
                rects.push((inst.id, rect));
                mores.extend(nv.more_rect().map(|r| (inst.id, r)));
            }
            mark(&mut drawn, p.item, End { at: nv.center, rect, opacity: style.opacity });
        }

        // 组件（进度……）和卡片画在同一层，样子来自主题 [component.<kind>]。
        self.pills.clear();
        self.navs.clear();
        // 笔迹和组件只画当前空间和展开的框（任意层）：各按自己的 parent 换算到当前空间。
        let shown = Shown::new(sp, cur, opened);
        for c in shown.spaces().flat_map(|s| &sp.spaces[s].components) {
            let (Some(place), Some(comp)) = (shown.place(c.parent), snap.components.get(&c.id)) else { continue };
            let (pos, k, kind) = (place.map(comp.pos), zoom as f32 * dpr * place.scale() as f32, c.kind);
            let [w, h] = c.size.map(|v| v * k / 2.0);
            let at = view.to_screen(pos).map(|v| v as f32);
            let rect = [at[0] - w, at[1] - h, at[0] + w, at[1] + h];
            if overlaps(rect, screen) {
                let feed = ui.views.and_then(|f| f.get(&c.id)).map(|f| &**f);
                let cx = BuildCx { theme, rect, k, dpr, seed: c.id.seed(), id: c.id, feed, lift: ui.lift, grip: false, leave: &[] };
                kind.build(&comp.data, &cx, &mut items);
                let hits = kind.hits(&comp.data, &cx);
                self.navs.extend(hits.iter().filter_map(|(r, h)| match h {
                    Hit::Nav(n) => Some((*r, c.id, *n)),
                    _ => None,
                }));
                self.pills.extend(hits);
            }
        }
        // 笔迹压在卡片上面；跟着卡的笔迹按成员现在的矩形重建：画了的卡用这一帧的真矩形，
        // 没画的按它在当前空间的位置和一个槽估（按 id 查，不在界面线程逐个找）。
        // 没画出来的卡：按它在当前空间的位置和尺寸估的世界矩形（提议框也用）。
        let estimate = |k: usize| {
            let (c, z) = (sp.pos_in(snap, k, cur), sp.scale_of(sp.items[k].space) / sp.scale_of(cur));
            let s = sp.items[k].size;
            [c[0] - s[0] * z / 2.0, c[1] - s[1] * z / 2.0, c[0] + s[0] * z / 2.0, c[1] + s[1] * z / 2.0]
        };
        let member_at = |id: Id| {
            let &k = sp.at.get(&id)?;
            if let Some(e) = &drawn[k] {
                let r = e.rect;
                let (a, b) = (view.to_world([r[0] as f64, r[1] as f64]), view.to_world([r[2] as f64, r[3] as f64]));
                return Some([a[0], a[1], b[0], b[1]]);
            }
            Some(estimate(k))
        };
        self.ink.frame(snap, sp, view, theme, ui.sketch, &shown, &member_at, &mut items);

        // ── 连线：当前空间和每个展开的框里的。两头都是这一帧画出来的矩形。
        let hovered_item = hovered.and_then(|id| sp.at.get(&id).copied());
        let near: HashSet<Id> = ui.selected.iter().chain(hovered.iter()).filter_map(|id| sp.at.get(id)).map(|&k| sp.items[k].node).collect();
        let confirmed = |id: &Id| snap.nodes.get(id).is_some_and(|n| n.status == Status::Confirmed);
        // 树状图里收起的框也连它里面的关系线（两种视图都画关系线）。
        let tree = ui.focus.filter(|f| f.tree);
        let tree_spaces: Vec<usize> = tree.iter().flat_map(|_| pulled.set.iter().filter_map(|&k| sp.items[k].frame)).collect();
        let mut real = Vec::new();
        let mut candidates = Vec::new();
        let mut lines = Vec::new();
        // 悬停的框：它的合并线拆回真实的线（两头都看得见时），设计见 space.md 规则 4、8。
        let real_of = |k: usize| sp.ancestors(k).find(|&x| drawn[x].is_some());
        // 线画在两头的代表之间（lift.rs，展开集合变了才重算）；只从这一帧画出来的子项找它是 a 端的线，不扫全部。
        let lit: Vec<usize> = shown.spaces().chain(tree_spaces.iter().copied()).collect();
        self.lift.update(cull.key, sp, snap, theme, &lit);
        // 走法是 lift.rs 平移好的，存的是线所在空间的局部坐标：换到当前空间再到屏幕。
        // 树状图里被拉出来的空间位置是临时的，没有走法（route::line 按两头直接走）。
        let path_of = |l: &Lifted| -> Option<Vec<Point>> {
            let place = shown.place_in(l.space).filter(|_| !l.path.is_empty())?;
            Some(l.path.iter().map(|p| view.to_screen(place.map([p[0] as f64, p[1] as f64])).map(|x| x as f32)).collect())
        };
        // 折线的圆角和没有走法时拐弯处的距离是世界单位，跟着缩放。
        let zf = zoom as f32;
        let (corner, stub) = (theme.edge.corner * zf * dpr, theme.edge.stub * zf * dpr);
        // 地图档的线从卡叠之间走、深一档（[frame.cover] line）：所有线同一种墨色和粗细，只换这两项。
        let map_line = (far == Far::Map).then_some(&theme.frame.cover.line);
        let restyle = |s: EdgeStyle| map_line.map_or(s, |l| EdgeStyle { color: l.color, width: l.width, ..s });
        let bundle_style = map_line.map_or_else(|| theme.edge.bundle.clone(), |l| kb_theme::Bundle { color: l.color, width: l.width, ..theme.edge.bundle.clone() });
        for l in self.touched.iter().flat_map(|&k| self.lift.from(k)) {
            let (Some(a), Some(b)) = (&drawn[l.a], &drawn[l.b]) else { continue };
            match &l.kind {
                Kind::Real { rel: r, style } => {
                    let rel = &snap.relations[*r];
                    candidates.push(Candidate {
                        a: a.at,
                        b: b.at,
                        near: near.contains(&rel.from) || near.contains(&rel.to),
                        suggested: rel.status == RelationStatus::Suggested,
                        confirmed: confirmed(&rel.from) && confirmed(&rel.to),
                        weight: style.weight,
                    });
                    real.push((*r, a, b, *style, l));
                }
                Kind::Bundle { rels, top } => {
                    let rels = self.lift.rels(rels);
                    let hot = hovered_item.is_some_and(|h| h == l.a || h == l.b);
                    if hot {
                        let mut split = false;
                        for &r in rels {
                            let rel = &snap.relations[r];
                            let ends = (sp.owner.get(&rel.from).and_then(|&k| real_of(k)), sp.owner.get(&rel.to).and_then(|&k| real_of(k)));
                            if let (Some(x), Some(y)) = ends
                                && x != y
                                && (x != l.a || y != l.b)
                                && (x != l.b || y != l.a)
                                && let Some(style) = style_of(theme, rel)
                                && let (Some(ea), Some(eb)) = (&drawn[x], &drawn[y])
                            {
                                candidates.push(Candidate { a: ea.at, b: eb.at, near: true, suggested: false, confirmed: true, weight: style.weight });
                                real.push((r, ea, eb, style, l));
                                split = true;
                            }
                        }
                        if split {
                            continue;
                        }
                    }
                    if (*top || hot)
                        && let Some((pts, _)) = route::line(path_of(l).as_deref(), a.rect, b.rect, stub, None)
                    {
                        edge::bundle(&mut lines, a, b, &pts, rels.len() as u32, &bundle_style, &theme.pencil, zf, dpr, snap.instances[sp.items[l.a].inst].id.seed() ^ snap.instances[sp.items[l.b].inst].id.seed(), corner);
                    }
                }
            }
        }
        let keep = budget::pick(&candidates, theme.edge.budget as usize);
        let mut edge_lines = Vec::new();
        for i in keep {
            let (r, a, b, style, l) = &real[i];
            // 走法只给留下的线换到屏幕：候选是看得见的卡上所有的线（远看几千条），预算只留几百条。
            let path = path_of(l);
            let rel = &snap.relations[*r];
            let seed = rel.from.seed() ^ rel.to.seed().rotate_left(17);
            // 手动弯法（design/line-bend.md）：正在拖的线挪到界面给的点，其余按快照里记在两头中心弦上的弯法；没弯过的照后台走法。
            let dragging = ui.bend.filter(|(k, _)| matches!(rel.kind, RelationKind::Semantic(_)) && k.is(rel)).map(|(_, p)| p);
            let stored = snap.bends.get(&Bend::id_of(rel.from, rel.to, &rel.kind)).map(|bd| Bend::point(a.at, b.at, bd.at));
            let bend = dragging.or(stored);
            let Some((pts, through)) = route::line(path.as_deref(), a.rect, b.rect, stub, bend) else { continue };
            edge::paint(&mut lines, a, b, &pts, &restyle(*style), &theme.pencil, zf, dpr, seed, corner);
            // 批注、命中和弯线把手只给语义关系：connect 能改的只有它（包含的批注写不进库，引用来自正文，空间父子来自位置）。
            let RelationKind::Semantic(_) = &rel.kind else { continue };
            let mut line = EdgeLine { rel: *r, path: pts, ends: [a.at, b.at], through, handle: through, bent: bend.is_some() };
            let fade = a.opacity.min(b.opacity);
            let desk = theme.global.background.0;
            let note = if ui.note_edit.is_some_and(|k| k.is(rel)) {
                edge::note(&mut lines, None, line.mid(), &theme.edge, desk, fade, zf, dpr)
            } else {
                basis.notes.get(r).and_then(|n| edge::note(&mut lines, Some(n), line.mid(), &theme.edge, desk, fade, zf, dpr))
            };
            // 批注盖着曲线中点：把手挪到批注外面（连命中范围一起让开），批注那块归写批注（design/line-bend.md）。
            if let Some(rect) = note {
                line.handle = line.past(rect, theme.edge.handle_hit * dpr);
            }
            // 把手：卡片级才有，鼠标靠近或正在拖时出一个小墨点，画在最上层；建议线没有（中点放确认 / 拒绝按钮）。
            let h = line.handle;
            let near = ui.cursor.is_some_and(|c| (c[0] - h[0]).hypot(c[1] - h[1]) <= theme.edge.handle_hit * dpr);
            if level == Lod::Card && rel.status != RelationStatus::Suggested && (near || dragging.is_some()) {
                let k = theme.edge.handle_radius * dpr;
                let [cr, cg, cb, ca] = theme.edge.handle_color.0;
                top.push(Prim::Fill { rect: [h[0] - k, h[1] - k, h[0] + k, h[1] + k], radius: k, corner: 1.0, color: [cr, cg, cb, ca * fade] });
            }
            edge_lines.push(line);
        }
        if let Some(t) = tree {
            tree_lines::paint(&mut lines, snap, sp, &drawn, &t.at, &theme.edge, zf, dpr);
        }
        self.edge_lines = edge_hit::Lines { lines: edge_lines, tolerance: theme.edge.hover * dpr, handle_hit: theme.edge.handle_hit * dpr, snap: Some(cull.snap.clone()) };
        // 提议框圈的位置不随视口变：成员往上爬到"所在空间是当前空间或展开的框"那一项（收起的框里的卡就是那个框），
        // 画出来了用这一帧的矩形，没画（在屏外）按位置估。
        let rect_of = |node: Id| {
            let x = sp.ancestors(*sp.owner.get(&node)?).find(|&x| shown.spaces().chain(tree_spaces.iter().copied()).any(|s| s == sp.items[x].space))?;
            if let Some(e) = &drawn[x] {
                return Some(e.rect);
            }
            let w = estimate(x);
            let (a, b) = (view.to_screen([w[0], w[1]]), view.to_screen([w[2], w[3]]));
            Some([a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32])
        };
        proposal::paint(&mut lines, ui.proposals, rect_of, theme, dpr, &mut self.proposals);
        // 悬停的卡四边中点的小墨点（树状图、聚焦里位置是临时的，不连；框不连）；拖线时再画一条淡墨预览线。
        self.anchors = hovered
            .filter(|_| level == Lod::Card && ui.focus.is_none() && !ui.ink)
            .and_then(|id| {
                let k = *sp.at.get(&id)?;
                (sp.items[k].frame.is_none()).then_some(())?;
                Some(Anchors { inst: id, rect: drawn[k].as_ref()?.rect, hit: theme.edge.anchor_hit * dpr })
            });
        if let Some(a) = &self.anchors {
            anchor::paint(&mut top, a.rect, &theme.edge, dpr);
        }
        if let Some(l) = ui.link {
            let [r, g, b, a] = theme.edge.anchor_color.0;
            top.push(Prim::Line { points: vec![l.start, l.to], color: [r, g, b, a * theme.edge.ghost_alpha], width: theme.edge.ghost_width * dpr });
        }
        // 框底、连线压在卡片下面：卡画完才知道各占多大，所以后算、插在纸的后面。
        let mut back = bodies;
        back.append(&mut lines);
        items.splice(paper_len..paper_len, back);
        items.append(&mut tabs);
        items.append(&mut top);
        // 悬停的节点在命中顺序里也排最后。
        if let Some(i) = rects.iter().position(|(k, _)| Some(*k) == hovered) {
            let r = rects.remove(i);
            rects.push(r);
        }
        self.index = hit::Index::new(rects, names, ui.selected);
        self.mores = mores;
        // 编辑记号盖在最上面：区域和文件夹的选中框、对齐线、框选框、手柄、尺寸小签。
        marks::paint(&mut items, &ui.marks, ui.selected, &self.index, snap, sp, theme, dpr);
        // 当前框的内容缩到视口的 exit 倍以下，或者当前框没了：报退出。
        let exit = lost || sp.spaces[cur].owner.is_some_and(|o| {
            let z = sp.items[o].size;
            let (w, h) = (z[0] / scale * zoom * dpr as f64, z[1] / scale * zoom * dpr as f64);
            (w / screen[2] as f64).max(h / screen[3] as f64) < fr.exit as f64
        });
        self.drawn = drawn;
        self.opened = shown.release();
        self.pulled = pulled;
        let shifting = self.shift.sweep() | self.grow.sweep();
        self.settled = !shifting;
        let animating = self.motion.sweep() | shifting | self.walk.unfold.sweep() | waiting;
        Frame { list: DrawList { background: theme.global.background.0, items }, edit, animating, enter, exit }
    }
}

/// 标签级是同一张纸：纸本身（大小、比例、纸色、圆角、纸边、棱、两层影）取这张卡在卡片级、同样状态下的样子
/// （悬停、选中时纸边和影子的变化也跟着），纸上的字按 [node.label]。换级时纸不变，只是字在变（kb-motion 过渡）。
fn same_paper(t: &mut NodeStyle, card: &NodeStyle) {
    (t.size, t.scale, t.radius, t.fill, t.fill_mode, t.edge, t.bevel, t.shadow, t.shadow2) =
        (card.size, card.scale, card.radius, card.fill, card.fill_mode, card.edge, card.bevel, card.shadow, card.shadow2);
    // 边框、闪卡露出的卡边、页签也是纸的一部分（[border.*] [heading.tab]）。
    (t.stroke, t.peek, t.hl.tab, t.hl.tab_x, t.hl.color) = (card.stroke, card.peek, card.hl.tab, card.hl.tab_x, card.hl.color);
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1]
}
