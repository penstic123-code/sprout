//! 白板这一帧：快照 + 视口 + 主题 → 绘制清单。
//! 每个画出来的节点每帧算出"目标样式"（级别、类型、区域、悬停……合并出来的），交给 kb-motion 过渡；
//! 级别切换、悬停、换主题都只是目标变了，没有各自的动画代码（design/visual.md）。
//! 画什么由 walk.rs 一次遍历挑出（design/recursive-expand.md）：框在屏幕上够大就摊开、一层层往里，总数不超过 `[frame] budget`。
//! 每一层按自己的有效缩放（缩放 × 累积比例）定级别；远看三档按正文的屏上像素（lod.rs `far`）：
//! 中间档每张卡还是它自己、只换纸上的字（glance.rs），地图档每个框收成一叠（cover.rs）、里面的卡不挑。和数据量成正比的（建 R 树、合并连线、解析内容）都在后台缓存里（cull.rs）：
//! `Board::new` 当场重建（离屏截图），`background` 之后交给调用方在后台线程上跑（`take_job` / `install`），
//! 没做好之前照旧画上一份缓存和它的快照。
//! 这里只排一帧的先后；各遍在 board/ 下各一个文件：挑和聚焦拉出（pick.rs）、框和卡（cards.rs）、组件（comps.rs）、
//! 连线（edges.rs）。画出来点得到的东西一帧画完一起换上（hits.rs），界面只问 `index()` 和 `hits()`。

mod cards;
mod comps;
mod drawn;
mod edges;
mod export;
mod hits;
mod pick;

use std::{collections::{HashMap, HashSet}, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_theme::{Lod, Theme};

pub use hits::{EdgeDest, EdgeTag, Hits};

/// 上一帧挑了多少（bench 报，design/map.md 第 10 节）。
#[derive(Default, Clone, Copy)]
pub struct Probe {
    /// 挑出来画的个数、展开的框数。
    pub picks: usize,
    pub opened: usize,
    /// 这一帧换代表重算了没有。
    pub lift_redone: bool,
}

/// 一帧里的几步，按先后。白板自己不读时钟（scripts/check-deps.ps1）：每做完一步报一声，要量时间的一方（bench）自己记。
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    /// 开始挑之前。
    Begin,
    Walk,
    Cards,
    /// 组件和笔迹。
    Comps,
    Lift,
    Edges,
    /// 连线之后的收尾：提议框、连接点、各层叠成一份、过渡表清扫（一帧报两次，要累加）。
    Rest,
    /// 命中表和编辑记号。
    Hit,
}

use crate::{
    order::Layer,
    anchor::{self, Anchors},
    basis::Basis,
    cull::{Cull, Job, Key},
    draw::{DrawList, Prim, Rect},
    hit, ink,
    lift::Lift,
    lod::{self, Far},
    marks, paper, proposal,
    space::{Config, Open, Shown, SpaceView},
    ui::{EditBox, Ui},
    viewport::Viewport,
    walk::{self, Walk},
};

/// 报一步做完。只借这一个字段：调它的地方 `Board` 的别的字段正借着。
fn reach(f: &mut Option<Box<dyn FnMut(Phase)>>, p: Phase) {
    if let Some(f) = f {
        f(p);
    }
}

pub struct Board {
    /// 当前空间第一层的级别（编辑卡片等界面逻辑问它）。
    lod: Lod,
    /// 远看三档（lod.rs `far`，带回差要上一帧的）。
    far: Far,
    /// 渲染器解不开的图（kb-render `Renderer::missing_images`，界面每帧交进来）：照片卡近看画占位，远看退回纸 + 标题。
    missing: Arc<HashSet<Arc<str>>>,
    hovered: Option<Id>,
    /// R7 悬停延迟追踪：(当前悬停的卡或区域实例 id, 开始悬停的时刻)；停满 [edge] hover_delay 才激活悬停关系。
    hover_focus: Option<(Id, f64)>,
    /// 这一帧画什么（walk.rs）：展开集合、各框级别、展开进度跨帧记在里面。
    walk: Walk,
    /// 挑出的卡片只在本帧使用。保留容量，避免全景平移时每帧重分配上万项。
    picks: Vec<walk::Pick>,
    probe: Probe,
    /// 每做完一步调一下（`on_phase`）；平时没有。
    phase: Option<Box<dyn FnMut(Phase)>>,
    /// 聚焦的这一圈拉到当前空间里（pick.rs）。
    pull: pick::Pull,
    /// 卡片这一遍跨帧留着的：样式过渡和几样缓存（cards.rs）。
    cards: cards::Cards,
    /// 连线选中高亮的平滑过渡（0 = 常态，1 = 选中）。
    edge_sel: kb_motion::Motion<f32>,
    /// 这一帧画出来的实例（drawn.rs）。
    drawn: drawn::Drawn,
    /// 上一帧画出来、点得到的东西（hits.rs）。
    hits: Hits,
    /// 笔迹（含空间索引）。
    ink: ink::Layer,
    /// 展开的框的表：每帧复用，不重新分配。
    opened: Vec<Open>,
    /// 这一组展开状态下要画的线（lift.rs）：展开集合变了才重算。
    lift: Lift,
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
    /// 设置 `[link]` 的自动链接门槛（`set_link`，打开知识库时给）；没给之前不认关键词。
    link: Option<kb_domain::LinkRule>,
    /// 量卡的人（ruler.rs）：拿着图片比例的查法（建白板时给）和白板此刻的主题；软件把它装进命令层，命令层量的卡和白板画的一样高。
    sizer: Arc<crate::ruler::Sizer>,
}

pub struct Frame {
    pub list: DrawList,
    /// 正在拖动的卡片图元（调用方可叠画在收集盒托盘与工具条之上；未拖动或无盖层时并回 `list`）。
    pub drag: Vec<Prim>,
    /// 正在编辑的卡片这一帧的位置（它在视野外就没有）。
    pub edit: Option<EditBox>,
    /// 还有过渡在跑：调用方继续请求重绘；否则静止不刷新。
    pub animating: bool,
    /// R7 悬停延迟倒计时（秒）：指针停在某对象上尚未满 [edge] hover_delay 时为 Some(剩余秒数)，调用方按此定时唤醒。
    pub hover_wait: Option<f64>,
}

/// 这一帧各遍都读的：缓存里的快照和空间、视口、主题、界面状态，和由它们定下的级别、远看档、悬停。
struct Cx<'a> {
    snap: &'a Snapshot,
    basis: &'a Basis,
    sp: &'a SpaceView,
    /// 当前空间（`SpaceView::spaces` 下标）。
    cur: usize,
    view: &'a Viewport,
    theme: &'a Theme,
    ui: &'a Ui<'a>,
    now: f64,
    level: Lod,
    far: Far,
    hovered: Option<Id>,
    /// R7 停满 [edge] hover_delay 后才激活的悬停对象（卡或区域）；扫过不闪。
    active_hover: Option<Id>,
    /// 这一帧换了什么（定样式过渡按哪一种走）。
    changed: Changed,
    zoom: f64,
    dpr: f32,
    screen: Rect,
    /// 纸的尺寸单位的下限（见 `unit_of`）。
    frozen: f32,
    /// 解不开的图（`Board::set_missing`）。
    missing: &'a Arc<HashSet<Arc<str>>>,
}

struct Changed {
    lod: bool,
    focus: bool,
    /// 上一帧和这一帧悬停的。
    hover: [Option<Id>; 2],
}

impl Cx<'_> {
    /// 纸的尺寸单位（样式单位 → 屏幕像素）：跟着缩放，但不小于进地图档（[lod] map）那一点的值——远看的纸、纸叠的纸边和影子
    /// 冻在那一刻，再远也不会细到看不见。
    fn unit_of(&self, k: f64) -> f32 {
        ((self.zoom * k) as f32 * self.dpr).max(self.frozen)
    }

    /// 当前空间里中心 at、大小 size 的框在屏幕上的矩形。
    fn to_rect(&self, at: [f64; 2], size: [f64; 2]) -> Rect {
        let v = self.view;
        let (a, b) = (v.to_screen([at[0] - size[0] / 2.0, at[1] - size[1] / 2.0]), v.to_screen([at[0] + size[0] / 2.0, at[1] + size[1] / 2.0]));
        [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32]
    }

    /// 没画出来的卡：按它在当前空间的位置和尺寸估的世界矩形（跟卡笔迹、提议框用）。
    fn estimate(&self, k: usize) -> [f64; 4] {
        let sp = self.sp;
        let (c, z) = (sp.pos_in(self.snap, k, self.cur), sp.scale_of(sp.items[k].space) / sp.scale_of(self.cur));
        let s = sp.items[k].size;
        [c[0] - s[0] * z / 2.0, c[1] - s[1] * z / 2.0, c[0] + s[0] * z / 2.0, c[1] + s[1] * z / 2.0]
    }

    /// 这个实例的样式过渡按哪一种走（主题 [motion]）。
    fn cause(&self, id: Id) -> &'static str {
        if self.changed.lod {
            "lod"
        } else if self.changed.focus {
            "focus"
        } else if self.changed.hover.contains(&Some(id)) {
            "hover"
        } else {
            "default"
        }
    }
}

/// 一帧的几层，从下往上：纸、展开的框底、连线、卡（收起的框、纸形、组件、笔迹）、框的名字、悬停和选中的那几张。
/// 框底和连线要等卡画完才知道各占多大，所以分开收、最后叠。
#[derive(Default)]
struct Layers {
    items: Vec<Prim>,
    bodies: Vec<Prim>,
    lines: Vec<Prim>,
    tabs: Vec<Prim>,
    top: Vec<Prim>,
    /// 正在拖动的卡片：单独收成一层，供界面叠在收集盒托盘与底部工具条上方。
    drag: Vec<Prim>,
    /// 每个展开的框画完自己的框底时 bodies 有多长（空间, 下标）：远看框里的线插在那里。
    trays: Vec<(usize, usize)>,
    /// 远看时展开的框里的线，按所在空间分开收（`lines_in`）。
    inner: HashMap<usize, Vec<Prim>>,
}

impl Layers {
    /// order() 排出的那一层。
    fn at(&mut self, l: Layer) -> &mut Vec<Prim> {
        match l {
            Layer::Base => &mut self.items,
            Layer::Top => &mut self.top,
            Layer::Drag => &mut self.drag,
        }
    }

    /// 一条线画进哪一层：远看（far）时展开的框里的线（space 不是当前空间）另收，叠的时候插在那个框的框底上面、里面子框的框底下面；
    /// 其余（近看的线、当前空间里的线）在 lines。
    fn lines_in(&mut self, far: bool, space: usize, cur: usize) -> &mut Vec<Prim> {
        if far && space != cur { self.inner.entry(space).or_default() } else { &mut self.lines }
    }

    /// 叠成一份：框底、连线插在纸（items 的前 paper 个）后面。近看线压在框底上（框里的线要看得见）；
    /// 远看（far）线垫在框底下面、不压托盘：当前空间的线在所有框底下面，框里的线紧贴在那个框的框底上面（`trays`）。
    fn stack(self, paper: usize, far: bool) -> (Vec<Prim>, Vec<Prim>) {
        let Layers { mut items, mut bodies, mut lines, mut tabs, mut top, drag, trays, mut inner } = self;
        let under = if far {
            interleave(&mut lines, bodies, &trays, &mut inner);
            lines
        } else {
            bodies.append(&mut lines);
            bodies
        };
        items.splice(paper..paper, under);
        items.append(&mut tabs);
        items.append(&mut top);
        (items, drag)
    }
}

/// 框底和框里的线归并进 `out`：每个框的线紧跟在它的框底后面（`trays` 按下标从小到大记着，框就是按画的先后记的）。
/// 一遍搬完：逐框往中间插会把后面的整段框底挪一次，框数平方（上万个框时一帧上百毫秒）。
fn interleave(out: &mut Vec<Prim>, bodies: Vec<Prim>, trays: &[(usize, usize)], inner: &mut HashMap<usize, Vec<Prim>>) {
    out.reserve(bodies.len() + inner.values().map(Vec::len).sum::<usize>());
    let mut rest = bodies.into_iter();
    let mut taken = 0;
    for &(space, at) in trays {
        out.extend(rest.by_ref().take(at - taken));
        taken = at;
        if let Some(mut v) = inner.remove(&space) {
            out.append(&mut v);
        }
    }
    out.extend(rest);
}

impl Board {
    pub fn new(config: Config) -> Self {
        Self {
            // 第一帧按视口的缩放重定（lod::level 带回差，从标签级起算）。
            lod: Lod::Label,
            far: Far::Near,
            missing: Arc::default(),
            hovered: None,
            hover_focus: None,
            walk: Walk::default(),
            picks: Vec::new(),
            probe: Probe::default(),
            phase: None,
            pull: pick::Pull::default(),
            cards: cards::Cards::default(),
            edge_sel: kb_motion::Motion::default(),
            drawn: drawn::Drawn::default(),
            hits: Hits::default(),
            ink: ink::Layer::default(),
            opened: Vec::new(),
            lift: Lift::default(),
            cull: None,
            asked: None,
            job: None,
            background: false,
            theme: None,
            config,
            link: None,
            sizer: Arc::new(crate::ruler::Sizer::new(None)),
        }
    }

    /// 量卡的人（带图片比例的查法，ruler.rs）：建白板时给，卡按图的比例长高；软件把同一个装进命令层。
    pub fn with_sizer(mut self, sizer: Arc<crate::ruler::Sizer>) -> Self {
        self.sizer = sizer;
        self
    }

    /// 自动链接的门槛（设置 `[link]`）：变了就重建一份缓存，卡面和反链按新门槛认。
    pub fn set_link(&mut self, rule: kb_domain::LinkRule) {
        if self.link.replace(rule) != Some(rule) {
            self.asked = None;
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
        // 线的命中记着画它那份快照（下标指它），换了缓存就跟着作废：一起放手，旧快照的最后一个引用才跟着旧缓存去后台。
        // 留到下一帧才换掉的话，一万张卡的旧快照就在界面线程上整份释放（十几毫秒，一帧卡住）。
        self.hits.edges = Default::default();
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
        (self.probe.picks, self.probe.opened)
    }

    /// 之后每帧做完一步就调 `f`（bench 量时间花在哪）。
    pub fn on_phase(&mut self, f: impl FnMut(Phase) + 'static) {
        self.phase = Some(Box::new(f));
    }

    pub fn probe(&self) -> Probe {
        self.probe
    }

    /// 正在画的那份缓存（快照和嵌套空间下标一致；还没做好时是 None）：用空间下标的地方只收它，不把快照和下标分开传。
    pub fn drawn(&self) -> Option<&Cull> {
        self.cull.as_deref()
    }

    /// 这个实例是不是框（里面装着别的卡），按正在画的缓存答（`SpaceView::at` 按 id 查，不扫全部实例）；缓存里没有就不是。
    pub fn is_frame(&self, id: Id) -> bool {
        self.drawn().and_then(|c| c.spaces.at.get(&id).map(|&k| c.spaces.items[k].frame.is_some())).unwrap_or(false)
    }

    /// 上一帧的命中表（区域名、框选、对齐吸附用，hit.rs）。
    pub fn index(&self) -> &hit::Index {
        &self.hits.index
    }

    /// 上一帧画出来、点得到的全部东西（卡的"⋯"、连接点、组件、连线、提议框）。
    pub fn hits(&self) -> &Hits {
        &self.hits
    }

    /// 世界点附近的笔迹（橡皮擦）。
    pub fn strokes_near(&self, p: [f64; 2], r: f64) -> Vec<Id> {
        self.ink.near(p, r)
    }

    /// 选中的笔迹合起来占的外框（当前空间坐标，含笔宽、箭头、手写字）：画这一帧时顺手量的，选中浮条用；没选中笔迹是 None。
    pub fn picked_stroke_box(&self) -> Option<[f64; 4]> {
        self.ink.picked_box()
    }

    /// 看得见的笔迹此刻在当前空间里的样子（ids 给了就只要这几条）。跟着卡的笔迹按上一帧画出来的卡矩形摆，和白板上看到的一致。
    pub fn placed_strokes(&self, ids: Option<&HashSet<Id>>, view: &Viewport) -> Vec<ink::export::Placed<'_>> {
        let at = |id: Id| {
            let r = self.hits.index.rect(id)?;
            let (a, b) = (view.to_world([f64::from(r[0]), f64::from(r[1])]), view.to_world([f64::from(r[2]), f64::from(r[3])]));
            Some([a[0], a[1], b[0], b[1]])
        };
        self.ink.placed(ids, &at)
    }

    /// 渲染器解不开的图（同一份按指针比，变了下一帧照着画）。
    pub fn set_missing(&mut self, missing: Arc<HashSet<Arc<str>>>) {
        self.missing = missing;
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.cards.set_reduced_motion(on);
        self.edge_sel.reduced = on;
        self.pull.set_reduced_motion(on);
        self.walk.unfold.reduced = on;
    }

    /// 缓存的键（主题版本、快照版本）变了就要一份新的：当场建，或交给后台。
    fn ask(&mut self, snap: &Arc<Snapshot>, theme: &Theme) {
        let want = (theme.version, snap.rev);
        if self.cull.as_ref().map(|c| (c.key, c.link)) == Some((want, self.link)) || self.asked == Some(want) {
            return;
        }
        let theme_arc = match &self.theme {
            Some(t) if t.version == theme.version => t.clone(),
            _ => {
                let t = self.theme.insert(Arc::new(theme.clone())).clone();
                self.sizer.set_theme(t.clone());
                t
            }
        };
        let prev = self.cull.as_ref().map(|c| c.basis.mentions.clone());
        let job = Job { key: want, snap: snap.clone(), theme: theme_arc, config: self.config, link: self.link, prev, aspect: self.sizer.aspect() };
        self.asked = Some(want);
        if self.background {
            self.job = Some(job);
        } else {
            self.cull = Some(Arc::new(job.run()));
        }
    }

    /// here：当前空间（框的实例 id；None = 根空间），唯一来源是界面的相机（kb-app camera.rs `here`）。
    /// ui：界面的临时状态（悬停、选中、拖动预览、框选、编辑）。now：秒。
    /// snap 是最新的快照：缓存按它重建，做好之前画的是缓存里那份。
    pub fn frame(&mut self, snap: &Arc<Snapshot>, view: &Viewport, here: Option<Id>, theme: &Theme, ui: &Ui, now: f64) -> Frame {
        let level = lod::level(view.zoom, &theme.lod, self.lod);
        let lod_changed = level != self.lod;
        self.lod = level;
        // 拖线时终点那张卡也算悬停；鼠标在悬停那张卡的连接点上（一半在卡外）时仍算悬停它，不然点一出现就消失。
        let probe = ui.cursor.or(ui.link.map(|l| l.to));
        let hits = &self.hits;
        let hovered = probe.and_then(|p| hits.index.top(p).or_else(|| hits.anchors.as_ref().filter(|a| a.at(p).is_some()).map(|a| a.inst)));
        let hover = [self.hovered, hovered];
        self.hovered = hovered;
        // R7 悬停延迟：卡、收起的框、展开的区域名/框身都纳入悬停对象，停满 [edge] hover_delay 才激活关系高亮。
        let hover_target = hovered.or_else(|| probe.and_then(|p| hits.index.name_at(p).or_else(|| hits.index.region_at(p))));
        let delay = f64::from(theme.edge.hover_delay);
        let (active_hover, hover_wait) = match (hover_target, self.hover_focus) {
            (Some(id), Some((prev, since))) if prev == id => {
                let elapsed = (now - since).max(0.0);
                if elapsed >= delay { (Some(id), None) } else { (None, Some(delay - elapsed)) }
            }
            (Some(id), _) => {
                self.hover_focus = Some((id, now));
                if delay <= 0.0 { (Some(id), None) } else { (None, Some(delay)) }
            }
            (None, _) => {
                self.hover_focus = None;
                (None, None)
            }
        };
        let focus_changed = self.pull.refocus(ui.focus);
        self.ask(snap, theme);
        let (zoom, dpr) = (view.zoom, view.dpr as f32);
        let screen = [0.0, 0.0, view.size[0] as f32, view.size[1] as f32];
        let mut layers = Layers::default();
        let origin = view.to_screen([0.0, 0.0]).map(|v| v as f32);
        paper::paint(&mut layers.items, &theme.global.texture, screen, origin, zoom as f32, dpr);
        let paper_len = layers.items.len();
        // 第一份缓存还没做好（刚打开）：先只画纸。
        let Some(cull) = self.cull.clone() else {
            return Frame { list: DrawList { background: theme.global.background.0, items: layers.items }, drag: Vec::new(), edit: None, animating: false, hover_wait };
        };
        let (snap, sp) = (&*cull.snap, &cull.spaces);
        // 当前框没了（删掉、撤销）：先画根空间（相机换上这份缓存时自己回地图，camera.rs `sync`）。
        let cur = here.and_then(|id| sp.at.get(&id)).and_then(|&k| sp.items[k].frame).unwrap_or(0);
        // 远看三档按当前空间里卡片正文的屏上像素（逻辑像素）定，整块白板同一档（样张也是一起切）：框里的卡和散卡同一个大小
        // （设置 [space] scale = 1），不用逐张判。框什么时候收成一块另按框里的卡标题逐框判（walk.rs）。
        let far = lod::far(sp.body as f64 * zoom, &theme.lod, self.far);
        self.far = far;
        let changed = Changed { lod: lod_changed, focus: focus_changed, hover };
        let cx = Cx { snap, basis: &cull.basis, sp, cur, view, theme, ui, now, level, far, hovered, active_hover, changed, zoom, dpr, screen, frozen: theme.lod.map / sp.body * dpr, missing: &self.missing };

        // ── 第一步：挑出这一帧要画的（只和看得见的成正比），聚焦的这一圈另外拉进来。
        self.picks.clear();
        let mut opened = std::mem::take(&mut self.opened);
        reach(&mut self.phase, Phase::Begin);
        let skip = self.pull.update(&cx, cull.key);
        let input = walk::Input { sp, snap, cur, view, theme, level, now, skip, drag: ui.drag, shift: ui.shift };
        self.walk.run(&input, &mut self.picks, &mut opened);
        self.probe = Probe { picks: self.picks.len(), opened: opened.len(), lift_redone: false };
        reach(&mut self.phase, Phase::Walk);
        self.pull.push(&cx, &mut self.picks);
        let shown = Shown::new(sp, cur, opened);

        // ── 第二步：画。框和卡；组件和卡同一层；笔迹压在卡上面；然后连线、提议框、连接点。
        self.drawn.reset(sp.items.len());
        let laid = self.cards.paint(&cx, cull.key, &shown, self.walk.body(), &self.picks, &mut self.drawn, &mut layers, &mut self.hits.foots);
        reach(&mut self.phase, Phase::Cards);
        if ui.focus.is_none() {
            comps::paint(&cx, &shown, &laid, &mut layers.items, &mut self.hits.pills, &mut self.hits.over);
        } else {
            self.hits.pills.clear();
            self.hits.over = comps::Over::default();
        }
        // 跟着卡的笔迹按成员现在的矩形重建：画了的卡用这一帧的真矩形，没画的按位置估（按 id 查，不在界面线程逐个找）。
        let drawn = &self.drawn;
        let member_at = |id: Id| {
            let &k = sp.at.get(&id)?;
            let Some(e) = drawn.get(k) else { return Some(cx.estimate(k)) };
            let r = e.rect;
            let (a, b) = (view.to_world([r[0] as f64, r[1] as f64]), view.to_world([r[2] as f64, r[3] as f64]));
            Some([a[0], a[1], b[0], b[1]])
        };
        let lit: Vec<usize> = shown.spaces().collect();
        // 深色材质的框（黑板）里没挑颜色的笔迹、连线换成粉笔白：从样式缓存读，浮条悬停预览当帧生效。
        let chalk = self.cards.chalk(&cx, lit.iter().copied());
        if ui.focus.is_none() {
            self.ink.frame(snap, sp, view, theme, ui.sketch, &shown, &member_at, &chalk, ui.selected_strokes, &mut layers.items);
        }
        reach(&mut self.phase, Phase::Comps);
        self.probe.lift_redone = self.lift.update(cull.key, sp, snap, theme, &lit, far != Far::Near);
        reach(&mut self.phase, Phase::Lift);
        let far_t = self.cards.far_t();
        let (edge_lines, edge_tags) = edges::paint(&cx, &self.lift, drawn, &shown, &cull.snap, &chalk, far_t, &mut self.edge_sel, &mut layers);
        self.hits.edges = edge_lines;
        self.hits.edge_tags = edge_tags;
        reach(&mut self.phase, Phase::Edges);
        // 提议框圈的位置不随视口变：成员往上爬到"所在空间是当前空间或展开的框"那一项（收起的框里的卡就是那个框），
        // 画出来了用这一帧的矩形，没画（在屏外）按位置估。
        let rect_of = |node: Id| {
            let x = sp.ancestors(*sp.owner.get(&node)?).find(|&x| lit.contains(&sp.items[x].space))?;
            if let Some(e) = drawn.get(x) {
                return Some(e.rect);
            }
            let w = cx.estimate(x);
            let (a, b) = (view.to_screen([w[0], w[1]]), view.to_screen([w[2], w[3]]));
            Some([a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32])
        };
        proposal::paint(&mut layers.lines, ui.proposals, rect_of, theme, dpr, &mut self.hits.proposals);
        // 悬停的卡或子白板四边中点的小墨点（聚焦里位置是临时的，不连）；悬停展开的子白板身子或标题签时也出连接点，方便从子白板拖出连线。
        let anchor_inst = hovered.or_else(|| probe.and_then(|p| self.hits.index.name_at(p).or_else(|| self.hits.index.region_at(p))));
        self.hits.anchors = anchor_inst.filter(|_| level == Lod::Card && ui.focus.is_none() && !ui.ink).and_then(|id| {
            let k = *sp.at.get(&id)?;
            let rect = drawn.get(k)?.rect;
            let side = anchor::nearest_side(rect, probe?);
            Some(Anchors { inst: id, rect, side, offset: anchor::offset(&theme.edge, dpr), hit: theme.edge.anchor_hit * dpr })
        });
        if let Some(a) = &self.hits.anchors {
            anchor::paint(&mut layers.top, a.rect, a.side, &theme.edge, dpr);
        }
        if let Some(l) = ui.link {
            let [r, g, b, a] = theme.edge.anchor_color.0;
            layers.top.push(Prim::Line { points: vec![l.start, l.to], color: [r, g, b, a * theme.edge.ghost_alpha], width: theme.edge.ghost_width * dpr });
        }
        let (mut items, drag) = layers.stack(paper_len, far_t >= 0.5);
        let rects = laid.rects;
        let first = rects.len() - laid.start.len();
        let seq: Vec<usize> = (0..rects.len()).map(|k| k.saturating_sub(first)).collect();
        reach(&mut self.phase, Phase::Rest);
        self.hits.index = hit::Index::new(rects, seq, laid.names, hovered, ui.selected, std::mem::take(&mut self.hits.over.covers));
        // 编辑记号盖在最上面：对齐线、框选框、手柄、尺寸小签。
        marks::paint(&mut items, &ui.marks, theme, dpr);
        reach(&mut self.phase, Phase::Hit);
        self.opened = shown.release();
        let animating = self.cards.sweep() | self.edge_sel.sweep() | self.pull.sweep() | self.walk.unfold.sweep();
        reach(&mut self.phase, Phase::Rest);
        Frame { list: DrawList { background: theme.global.background.0, items }, drag, edit: laid.edit, animating, hover_wait }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use kb_domain::{Instance, Node, Region, Relation, RelationKind, Status};

    use super::*;

    /// P0-8 & P1-13：进入深色黑板子空间时铺满视口底色；展开父框时祖先框与框内子卡之间的语义关系可见可命中。
    #[test]
    fn dark_subboard_paints_backdrop_and_lifts_ancestor_semantic_link() {
        let theme = kb_theme::load(&[]).unwrap();
        let region_id = Id(1);
        let frame_node = Id(10);
        let frame_inst = Id(100);
        let child_node = Id(11);
        let child_inst = Id(101);
        let snap = Arc::new(Snapshot {
            regions: [(region_id, Region { id: region_id, name: "main".into(), bounds: [0.0; 4], style: None, page: None })].into(),
            nodes: [
                (frame_node, Node { id: frame_node, kind: "group".into(), status: Status::Confirmed, title: "黑板框".into(), body: String::new(), aliases: Vec::new() }),
                (child_node, Node { id: child_node, kind: "note".into(), status: Status::Confirmed, title: "子卡".into(), body: "正文".into(), aliases: Vec::new() }),
            ]
            .into(),
            instances: vec![
                Instance { id: frame_inst, node: frame_node, region: region_id, parent: None, pos: [0.0, 0.0], size: Some([600.0, 500.0]), style: Some("frame = \"blackboard\"".into()), pad: None, z: None },
                Instance { id: child_inst, node: child_node, region: region_id, parent: Some(frame_inst), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None },
            ],
            relations: vec![
                Relation::new(frame_node, child_node, RelationKind::Contains),
                Relation::new(frame_node, child_node, RelationKind::Semantic("supports".into())),
            ],
            ..Snapshot::default()
        });
        let cfg = Config { geometry: kb_layout::space::Geometry { slot: [260.0, 240.0], pad: 40.0, scale: 1.0, pads: [24.0, 64.0], title_band: 0.1, title_max: 0.25 }, lines: 3 };
        let mut board = Board::new(cfg);
        let empty = HashSet::new();
        let ui = Ui { selected: &empty, ..Ui::default() };
        let view = Viewport { pan: [500.0, 400.0], zoom: 1.0, dpr: 1.0, size: [1000.0, 800.0] };

        // 1. 根空间里父框展开：祖先框 ↔ 框内子卡的语义连线必须生成可命中的 EdgeLine。
        let _ = board.frame(&snap, &view, None, &theme, &ui, 1.0);
        assert!(!board.hits().edges.lines.is_empty(), "展开父框时祖先-后代语义连线应可见并可命中");

        // 2. 进入黑板子空间内部：底层应铺满与视口同大的黑板底色矩形，避免粉笔白隐身。
        let sub_frame = board.frame(&snap, &view, Some(frame_inst), &theme, &ui, 2.0);
        let has_dark_backdrop = sub_frame.list.items.iter().any(|p| match p {
            Prim::Fill { rect, color, .. } => rect[0] == 0.0 && rect[1] == 0.0 && rect[2] == 1000.0 && rect[3] == 800.0 && color[3] > 0.5 && color[0] < 0.4,
            _ => false,
        });
        assert!(has_dark_backdrop, "进入黑板子空间后必须绘制全视口深色容器底面");
    }

    /// design/map.md「唯一的判断」：平移不改变哪些框打开（同一缩放下，没撞到总量上限）。
    #[test]
    fn panning_does_not_change_which_frames_show() {
        let theme = kb_theme::load(&[]).unwrap();
        let region = Id(1);
        // 四层套框 10 ⊃ 20 ⊃ 30 ⊃ 40，每层另有两张卡（框里多半是卡，读不读得出按卡算）。
        let sizes = [[16000.0, 12000.0], [6000.0, 4400.0], [3600.0, 2600.0], [1800.0, 1400.0]];
        let mut nodes = Vec::new();
        let mut instances = Vec::new();
        let mut relations = Vec::new();
        for (level, size) in sizes.iter().enumerate() {
            let frame = (level as i64 + 1) * 10;
            let outer = (level > 0).then(|| Id((frame - 10 + 100) as _));
            for (n, kind, size) in [(frame, "group", Some(*size)), (frame + 1, "note", None), (frame + 2, "note", None)] {
                let parent = if n == frame { outer } else { Some(Id((frame + 100) as _)) };
                nodes.push((Id(n as _), Node { id: Id(n as _), kind: kind.into(), status: Status::Confirmed, title: "一张卡".into(), body: "正文".into(), aliases: Vec::new() }));
                let pos = if n == frame { [0.0, 0.0] } else { [(n - frame) as f64 * 150.0 - 225.0, 0.0] };
                instances.push(Instance { id: Id((n + 100) as _), node: Id(n as _), region, parent, pos, size, style: None, pad: None, z: None });
                if let Some(p) = parent {
                    relations.push(Relation::new(Id(p.0 - 100), Id(n as _), RelationKind::Contains));
                }
            }
        }
        let snap = Arc::new(Snapshot {
            regions: [(region, Region { id: region, name: "main".into(), bounds: [0.0; 4], style: None, page: None })].into(),
            nodes: nodes.into_iter().collect(),
            instances,
            relations,
            ..Snapshot::default()
        });
        let cfg = Config { geometry: kb_layout::space::Geometry { slot: [260.0, 240.0], pad: 40.0, scale: 1.0, pads: [24.0, 64.0], title_band: 0.1, title_max: 0.25 }, lines: 3 };
        let mut board = Board::new(cfg);
        let empty = HashSet::new();
        let ui = Ui { selected: &empty, ..Ui::default() };
        let mut seen = Vec::new();
        for (n, pan) in [[500.0, 400.0], [250.0, 250.0], [760.0, 560.0], [500.0, 400.0]].into_iter().enumerate() {
            let view = Viewport { pan, zoom: 0.3, dpr: 1.0, size: [1000.0, 800.0] };
            // 等展开 / 收起走完再看。
            let _ = board.frame(&snap, &view, None, &theme, &ui, 10.0 * (n + 1) as f64);
            let _ = board.frame(&snap, &view, None, &theme, &ui, 10.0 * (n + 1) as f64 + 5.0);
            seen.push([10, 20, 30, 40].map(|n| board.index().is_region(Id(n + 100))));
        }
        assert!(seen[0][0], "这一缩放下最外层打开：{seen:?}");
        assert!(seen.iter().all(|s| *s == seen[0]), "平移改变了哪些框打开：{seen:?}");
    }

    /// design/map.md R5：卡和组件按 (z, id) 排成一个序，点中的顺序和画的一致。
    /// 三个东西叠在 (525, 400)：卡 A（id 101）、组件（id 102）、卡 B（id 103）；调组件和 A 的 z 看谁在上。
    #[test]
    fn cards_and_components_stack_by_z_then_id() {
        let theme = kb_theme::load(&[]).unwrap();
        let region = Id(1);
        let node = |n: u128| (Id(n), Node { id: Id(n), kind: "note".into(), status: Status::Confirmed, title: "卡".into(), body: "正文".into(), aliases: Vec::new() });
        let comp = |z: f64| kb_domain::Component { id: Id(102), kind: kb_domain::progress::KIND.into(), region, parent: None, pos: [25.0, 0.0], size: None, data: r#"{"title":"进度","track":"learning","state":"practicing"}"#.into(), z };
        let cfg = Config { geometry: kb_layout::space::Geometry { slot: [260.0, 240.0], pad: 40.0, scale: 1.0, pads: [24.0, 64.0], title_band: 0.1, title_max: 0.25 }, lines: 3 };
        let at = [525.0f32, 400.0];
        // 返回：组件画在几张卡之后；点 at 处最上面的卡。
        let run = |a_z: Option<f64>, comp_z: f64| {
            let inst = |id: u128, n: u128, x: f64, z: Option<f64>| Instance { id: Id(id), node: Id(n), region, parent: None, pos: [x, 0.0], size: None, style: None, pad: None, z };
            let snap = Arc::new(Snapshot {
                regions: [(region, Region { id: region, name: "main".into(), bounds: [0.0; 4], style: None, page: None })].into(),
                nodes: [node(1), node(3)].into(),
                instances: vec![inst(101, 1, 0.0, a_z), inst(103, 3, 50.0, None)],
                components: [(Id(102), comp(comp_z))].into(),
                ..Snapshot::default()
            });
            let mut board = Board::new(cfg);
            let empty = HashSet::new();
            let ui = Ui { selected: &empty, ..Ui::default() };
            let view = Viewport { pan: [500.0, 400.0], zoom: 1.0, dpr: 1.0, size: [1000.0, 800.0] };
            let _ = board.frame(&snap, &view, None, &theme, &ui, 1.0);
            let _ = board.frame(&snap, &view, None, &theme, &ui, 2.0);
            (board.hits.over.spans.first().map(|s| s.1), board.index().top(at))
        };
        assert_eq!(run(None, 0.0), (Some(1), Some(Id(103))), "(0,101) < (0,102) < (0,103)：组件夹在两张卡中间，卡 B 盖住它");
        assert_eq!(run(None, 1.0), (Some(2), None), "组件 z 最大：在两张卡上面，点到的是组件，不是卡");
        assert_eq!(run(None, -1.0), (Some(0), Some(Id(103))), "组件 z 最小：在两张卡下面");
        assert_eq!(run(Some(2.0), 1.0), (Some(1), Some(Id(101))), "卡 A 的 z 最大：盖过 B 和组件，最上面的卡是 A");
    }

    /// M2 R7 悬停延迟与屏幕边缘去处签：指针扫过不闪，停满 hover_delay 后激活并生成屏外去处签；移开后清空。
    #[test]
    fn hover_delay_and_offscreen_edge_tags() {
        let theme = kb_theme::load(&[]).unwrap();
        let region = Id(1);
        let a_node = Id(10);
        let b_node = Id(11);
        let a_inst = Id(100);
        let b_inst = Id(101);
        let snap = Arc::new(Snapshot {
            regions: [(region, Region { id: region, name: "main".into(), bounds: [0.0; 4], style: None, page: None })].into(),
            nodes: [
                (a_node, Node { id: a_node, kind: "note".into(), status: Status::Confirmed, title: "源卡".into(), body: "正文".into(), aliases: Vec::new() }),
                (b_node, Node { id: b_node, kind: "note".into(), status: Status::Confirmed, title: "远处目标".into(), body: "正文".into(), aliases: Vec::new() }),
            ]
            .into(),
            instances: vec![
                Instance { id: a_inst, node: a_node, region, parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None },
                Instance { id: b_inst, node: b_node, region, parent: None, pos: [5000.0, 0.0], size: None, style: None, pad: None, z: None },
            ],
            relations: vec![Relation::new(a_node, b_node, RelationKind::Semantic("supports".into()))],
            ..Snapshot::default()
        });
        let cfg = Config { geometry: kb_layout::space::Geometry { slot: [260.0, 240.0], pad: 40.0, scale: 1.0, pads: [24.0, 64.0], title_band: 0.1, title_max: 0.25 }, lines: 3 };
        let mut board = Board::new(cfg);
        let empty = HashSet::new();
        let view = Viewport { pan: [500.0, 400.0], zoom: 1.0, dpr: 1.0, size: [1000.0, 800.0] };
        // 先画一帧建立命中表。
        let _ = board.frame(&snap, &view, None, &theme, &Ui { selected: &empty, ..Ui::default() }, 1.0);
        // 指针刚移上源卡中心（500, 400）：未满 hover_delay，不出边缘去处签，但报出 hover_wait。
        let f1 = board.frame(&snap, &view, None, &theme, &Ui { cursor: Some([500.0, 400.0]), selected: &empty, ..Ui::default() }, 2.0);
        assert!(f1.hover_wait.is_some(), "未满悬停延迟应返回等待时间");
        assert!(board.hits().edge_tags.is_empty(), "指针刚移上不应立刻闪烁去处签");
        // 停满 hover_delay 后：激活悬停关系，右侧屏幕边缘生成指向「远处目标」的去处签。
        let t_ready = 2.0 + f64::from(theme.edge.hover_delay) + 0.05;
        let f2 = board.frame(&snap, &view, None, &theme, &Ui { cursor: Some([500.0, 400.0]), selected: &empty, ..Ui::default() }, t_ready);
        assert!(f2.hover_wait.is_none());
        assert_eq!(board.hits().edge_tags.len(), 1, "屏外关系应生成一枚去处签");
        assert_eq!(board.hits().edge_tags[0].side, 1, "目标在右侧，去处签应在右边缘");
        assert_eq!(board.hits().edge_tags[0].dests[0].node, b_node);
        // 移开指针：清空去处签。
        let _ = board.frame(&snap, &view, None, &theme, &Ui { cursor: Some([10.0, 10.0]), selected: &empty, ..Ui::default() }, t_ready + 0.1);
        assert!(board.hits().edge_tags.is_empty(), "指针移开后应清空去处签");
    }

    /// M2 白板卡面双链命中：近看正文可见时 `Hits::link_at` 命中双链并返回目标节点 id，非链接处返回 None。
    #[test]
    fn card_body_wikilink_hit_returns_target_node() {
        let theme = kb_theme::load(&[]).unwrap();
        let region = Id(1);
        let src_node = Id(20);
        let dst_node = Id(21);
        let snap = Arc::new(Snapshot {
            regions: [(region, Region { id: region, name: "main".into(), bounds: [0.0; 4], style: None, page: None })].into(),
            nodes: [
                (src_node, Node { id: src_node, kind: "note".into(), status: Status::Confirmed, title: "目录卡".into(), body: "请看 [[目标笔记]] 说明".into(), aliases: Vec::new() }),
                (dst_node, Node { id: dst_node, kind: "note".into(), status: Status::Confirmed, title: "目标笔记".into(), body: "详情".into(), aliases: Vec::new() }),
            ]
            .into(),
            instances: vec![
                Instance { id: Id(200), node: src_node, region, parent: None, pos: [0.0, 0.0], size: Some([260.0, 200.0]), style: None, pad: None, z: None },
                Instance { id: Id(201), node: dst_node, region, parent: None, pos: [600.0, 0.0], size: None, style: None, pad: None, z: None },
            ],
            ..Snapshot::default()
        });
        let cfg = Config { geometry: kb_layout::space::Geometry { slot: [260.0, 240.0], pad: 40.0, scale: 1.0, pads: [24.0, 64.0], title_band: 0.1, title_max: 0.25 }, lines: 3 };
        let mut board = Board::new(cfg);
        let empty = HashSet::new();
        let view = Viewport { pan: [500.0, 400.0], zoom: 1.0, dpr: 1.0, size: [1000.0, 800.0] };
        let _ = board.frame(&snap, &view, None, &theme, &Ui { selected: &empty, ..Ui::default() }, 1.0);
        let links = &board.hits().foots.iter().find(|(id, _)| *id == Id(200)).expect("应有卡面命中记录").1.links;
        assert_eq!(links.len(), 1, "应记录一条正文双链命中框");
        let (target, r) = links[0];
        assert_eq!(target, dst_node);
        let mid = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
        assert_eq!(board.hits().link_at(mid), Some(dst_node), "点在双链矩形内应返回目标节点 id");
        assert_eq!(board.hits().link_at([10.0, 10.0]), None, "点在卡外不应命中双链");
    }
}
