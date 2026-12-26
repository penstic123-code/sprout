//! 画布上的鼠标手势（ui-redesign.md「白板编辑规矩」）：单击选中、Shift 加减选、先选中才能拖（拖选中的卡移动整组，吸网格、只拖一张时吸别的卡的边 / 中线；
//! 按在没选中的卡、框上拖和按在空白处一样：平移，Shift 是框选；没拖就松手才选中它）、
//! 拖空白处平移、Shift 拖空白处框选（卡碰到就选、区域整块框进来）、近看点区域名选中区域（远看飞过去）、双击、拖线的把手弯线、
//! 四角改大小（动的边吸网格，Shift 锁比例，Alt 从中心往两边长）。
//! 只管手势和选中状态，不画、不写库：松手时把"该做什么"交给调用方（Action）。吸附的规则在 kb-scene snap.rs，手柄的位置在 marks.rs。
//! 松手之后、白板画上新快照之前的样子不归这里：调用方发请求时按票号推进 overlay.rs，松手的 Action 带着它要的量。
//! 命中查询问白板（上一帧的命中表）。位置都是屏幕物理像素；吸附在当前空间的世界单位里算。
//! 拖动、改大小的每次移动不分配：别的卡的外框在按下时抄进一块复用的缓冲。

use std::{collections::HashSet, time::{Duration, Instant}};

use crate::selection::Selection;
use kb_domain::{Bend, Id, RelationStatus, Snapshot};
use kb_theme::{EditRule, Lod};
use kb_scene::{
    Board, Viewport,
    draw::{Point, Rect},
    edge_hit::{EdgeKey, EdgeLine},
    marks::{self, Handles, Marks},
    snap::{self, Box2, Snapped},
    ui::Link,
};

/// 两次按下算双击的最大间隔（和 Windows 默认的双击时间一致）和最大位移（物理像素）。
pub const DOUBLE_CLICK: Duration = Duration::from_millis(500);
pub const DOUBLE_SLOP: f64 = 6.0;

/// 修饰键：Shift 加减选 / 框选 / 锁比例，Alt 从中心改大小。
#[derive(Clone, Copy, Debug, Default)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
}

/// 此刻能改大小的那张卡（只选中一张、不是区域、没锁）：画出来的屏幕矩形、给哪些手柄、
/// k = 它的局部单位 / 当前空间的世界单位（框里的卡缩着画），min = 最小尺寸（局部单位）。
#[derive(Clone, Copy, Debug)]
pub struct Grab {
    pub id: Id,
    pub rect: Rect,
    pub set: Handles,
    pub k: f64,
    pub min: [f64; 2],
}

pub enum Action {
    /// 把选中的实例平移 delta（世界单位）。
    Move(HashSet<Id>, [f64; 2]),
    /// 单击（没拖）：松手处的世界位置。拿着卡片 / 文字 / 白板放置工具时用它建东西（canvas.rs `release`）。
    Tap([f64; 2]),
    /// 双击某张卡：编辑它。
    Edit(Id),
    /// 双击改大小的手柄：这张卡回到自动大小（canvas.rs，move 的 size 写 [0, 0]）。
    AutoSize(Id),
    /// 双击空白（卡片级）：在这个世界位置新建一张卡并进编辑（canvas.rs `create_at`，和 N 同一条路）。
    New([f64; 2]),
    /// 点区域名、远看时双击区域空地：飞过去装下这块区域。
    Fit(Id),
    /// 单击白板卡面上的双链（未拖动）：压返回栈并飞向目标节点（design/map.md 第 5 节）。
    JumpLink(Id),
    /// 双击一条线：写它的批注。
    Note(EdgeLine),
    /// 从某张卡的连接点拖线，在这个屏幕位置松手：连到那里的卡（谁能连由窗口判断）。
    Link(Id, [f64; 2]),
    /// 拖线的把手松手：这条线弯成 (at, through)——at 是弦上的 [沿弦, 离弦]（kb_domain::Bend），through 是曲线中点此刻的世界位置（覆盖照它画）；
    /// 双击弯过的线的把手是 None，回到自动走线。
    Bend(EdgeKey, Option<([f32; 2], [f64; 2])>),
    /// 改大小松手：中心挪 shift、新尺寸 size，都是实例自己的局部单位；drag 是同一挪动在当前空间的世界单位（覆盖照它画）。
    /// 普通卡的四角同时指定宽高，即使只沿水平方向拖动也保留看到的高度。
    Resize { id: Id, shift: [f64; 2], drag: [f64; 2], size: [f64; 2] },
    /// 视图里的一行（节点 id）：拖过了就是松手时那张卡中心的屏幕位置（交给落点算写什么），没拖就是 None（点开它）。
    Row(Id, Option<[f64; 2]>),
    /// 按在日历、时间线的画面空处拖了一段松手（视图组件 id、屏幕上拖了多少）：翻不翻、翻哪边由 `components::view::turn` 定。
    Swipe(Id, [f32; 2]),
}

enum Gesture {
    Idle,
    /// 按在空白处、连线或没选中的卡、框上（pick / pick_edge）：拖就平移（last 是上一次的位置），没拖就松手 = 选中它，没有就清掉选中。
    /// pager：按在日历、时间线的画面空处（视图组件 id）：拖动不平移白板，松手交给翻页。
    Pan { start: [f64; 2], last: [f64; 2], moved: bool, pick: Option<Id>, pick_edge: Option<EdgeKey>, pager: Option<Id> },
    /// 按在已选中的卡、框上：拖就带着整个选中移动；没拖动就松手，选中收窄到它（Shift 则取消它）。
    /// grip：按下处的世界坐标（抓取点），位移 = 指针此刻的世界坐标 − grip：拖动中滚轮缩放、触控板平移、相机还在动，卡都钉在手底下。
    /// start、now 是指针的屏幕位置，只用来判断拖没拖（阈值是屏幕像素）。
    /// from：按下时选中的那些合起来的外框（世界）；still：选中里有锁住的，不动；named：按在区域名上，没拖动就松手还要飞过去；
    /// link：按在卡面正文双链上，没拖动就松手飞向目标节点。
    Drag { start: [f64; 2], now: [f64; 2], grip: [f64; 2], id: Id, moved: bool, from: Option<Box2>, still: bool, named: bool, link: Option<Id> },
    /// 按在空白处或没选中的卡、框上（pick / pick_edge）：拖就框选；没拖就松手 = Shift 加减选，或普通点击选中 / 清掉选中。
    Marquee { start: [f64; 2], now: [f64; 2], moved: bool, base: HashSet<Id>, pick: Option<Id>, pick_edge: Option<EdgeKey>, additive: bool },
    /// 按在连接点上：从 from 卡的 start（屏幕上的连接点）拖出一条线。
    Link { from: Id, side: usize, start: [f64; 2], now: [f64; 2] },
    /// 按在线的把手上。ends 是两头卡片的中心（弯法的弦），grab 是曲线中点减去按下处，都是世界坐标：
    /// 拖动中滚轮缩放、相机移动都不影响结果。曲线中点跟着鼠标平移（把手可能让开了批注，不在中点上）。start、now 是鼠标的屏幕位置。
    Bend { key: EdgeKey, ends: [[f64; 2]; 2], grab: [f64; 2], start: [f64; 2], now: [f64; 2], moved: bool },
    /// 按在手柄上：rect 是按下时卡的外框（世界），handle 是哪个手柄（每轴 -1 / 0 / 1），min 是最小尺寸（世界）。
    Resize { grab: Grab, rect: Box2, handle: [i8; 2], min: [f64; 2], start: [f64; 2], now: [f64; 2], moved: bool, reset: bool },
    /// 按在视图里的一行（卡）上（design/views.md）：grab 是那张卡的中心减按下处，松手时按卡中心算落点，卡不跳。
    Row { node: Id, grab: [f64; 2], start: [f64; 2], now: [f64; 2], moved: bool },
}

pub struct Interact {
    gesture: Gesture,
    pub sel: Selection,
    last_click: Option<(Instant, [f64; 2])>,
    /// 双击还原只认同一张卡同一角的两次单击，选中卡片的那一下不算。
    last_handle: Option<(Instant, Id, [i8; 2], [f64; 2])>,
    /// 点区域名飞过去的那一下（按下时刻、区域）。镜头一动名字就挪了位置，位置不能再比；第二下还按在这个名字上就算双击改名。
    flown: Option<(Instant, Id)>,
    /// 这一下的修饰键（按下、移动、松手时更新）。
    mods: Mods,
    /// 这一下按下时 [edit] 的数：拖动阈值（物理像素）、对齐吸附（逻辑像素）、网格（世界单位）。
    slop: f64,
    tol: f64,
    grid: f64,
    /// 只拖一张卡时别的卡的外框（世界），按下时抄进来；缓冲跨手势复用。
    others: Vec<Box2>,
    /// 改大小的那张自己（预览走 drag 的偏移，要一个集合）。
    one: HashSet<Id>,
    /// 这一下拖动里真正被拖的卡（`kb_layout::space::lifted`）：拖动中选中集合不变，算一次，每帧读这一份。按下时作废。
    lift: Option<HashSet<Id>>,
    /// 空白处左键拖动是否为框选（false = 平移画布，true = 框选卡片；Shift 始终框选）。
    pub drag_marquee: bool,
}

/// 拖弯时曲线中点此刻的世界位置：鼠标换到世界坐标再加上按下时的 grab。
fn through(view: &Viewport, now: [f64; 2], grab: [f64; 2]) -> [f64; 2] {
    let w = view.to_world(now);
    [w[0] + grab[0], w[1] + grab[1]]
}

/// 拖动的位移（世界）：指针此刻的世界坐标减去按下时的抓取点 grip。抓取偏移在按下时记一次，之后只用这一套换算。
fn carry(view: &Viewport, grip: [f64; 2], now: [f64; 2]) -> [f64; 2] {
    let w = view.to_world(now);
    [w[0] - grip[0], w[1] - grip[1]]
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// 屏幕矩形 → 世界外框。
fn world(view: &Viewport, r: Rect) -> Box2 {
    let (a, b) = (view.to_world([r[0] as f64, r[1] as f64]), view.to_world([r[2] as f64, r[3] as f64]));
    [a[0], a[1], b[0], b[1]]
}

/// 世界外框 → 屏幕矩形。
fn screen(view: &Viewport, r: Box2) -> Rect {
    let (a, b) = (view.to_screen([r[0], r[1]]), view.to_screen([r[2], r[3]]));
    [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32]
}

fn centre(r: Box2) -> [f64; 2] {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

impl Interact {
    pub fn new() -> Self {
        Self {
            gesture: Gesture::Idle,
            sel: Selection::default(),
            last_click: None,
            last_handle: None,
            flown: None,
            mods: Mods::default(),
            slop: 0.0,
            tol: 0.0,
            grid: 0.0,
            others: Vec::new(),
            one: HashSet::new(),
            lift: None,
            drag_marquee: false,
        }
    }

    /// grab：此刻能改大小的那张卡（canvas.rs 给）；按在它的手柄上就开始改大小。locked：哪些卡锁住了（不跟着拖）。
    /// placing：当前处于卡片 / 文字 / 白板放置工具，直接按平移手势走、不与子白板或卡片选中冲突。
    #[allow(clippy::too_many_arguments)]
    pub fn press(&mut self, p: [f64; 2], mods: Mods, board: &Board, view: &Viewport, at: Instant, grab: Option<Grab>, locked: &dyn Fn(Id) -> bool, rule: &EditRule, placing: bool) -> Option<Action> {
        self.mods = mods;
        (self.slop, self.tol, self.grid) = (rule.slop * view.dpr, rule.snap, rule.grid);
        let previous = self.last_handle.take();
        if placing {
            self.last_click = None;
            self.gesture = Gesture::Pan { start: p, last: p, moved: false, pick: None, pick_edge: None, pager: None };
            return None;
        }
        let pf = p.map(|v| v as f32);
        if let Some(g) = grab
            && let Some(mut handle) = marks::handle_at(g.rect, g.set, pf, rule, view.dpr as f32)
        {
            self.last_click = None;
            self.flown = None;
            let reset = previous.is_some_and(|(t, id, corner, q)| {
                id == g.id && corner == handle && at - t <= DOUBLE_CLICK && dist(p, q) <= DOUBLE_SLOP
            });
            self.last_handle = Some((at, g.id, handle, p));
            // 自由文字只改宽：角手柄也只动左右。
            if g.set == Handles::Width {
                handle[1] = 0;
            }
            self.one.clear();
            self.one.insert(g.id);
            let min = g.min.map(|v| v / g.k);
            self.gesture = Gesture::Resize { grab: g, rect: world(view, g.rect), handle, min, start: p, now: p, moved: false, reset };
            return None;
        }
        // 按在连接点上：开始拖线（不选中、不算点击）。
        if let Some((from, side, at)) = board.hits().anchor_at(pf) {
            self.last_click = None;
            self.gesture = Gesture::Link { from, side, start: at.map(|v| v as f64), now: p };
            return None;
        }
        // 区域名压在卡上面（名字最后画）：点到名字就是区域。
        let name = board.index().name_at(pf);
        let hit = name.or_else(|| board.index().top(pf)).or_else(|| board.index().comp_at(pf));
        // 线的把手和线本身在卡外才算（线压在卡下面），但优先于展开框的空白背景（线画在框背景之上）。
        let handle = board.hits().edges.handle_at(pf).filter(|l| {
            hit.is_none() && (board.lod() == Lod::Card || self.sel.edge().is_some_and(|k| k.is(board.hits().edges.relation(l))))
        });
        let edge_hit = hit.is_none().then(|| board.hits().edges.near(pf)).flatten();
        let again = self.flown.take().is_some_and(|(t, f)| at - t <= DOUBLE_CLICK && name == Some(f));
        if again || self.last_click.take().is_some_and(|(t, q)| at - t <= DOUBLE_CLICK && dist(p, q) <= DOUBLE_SLOP) {
            self.gesture = Gesture::Idle;
            // 双击弯过的线的把手：回到自动走线。没弯过的线上双击照旧写批注。
            if let Some(line) = handle.filter(|l| l.bent) {
                return Some(Action::Bend(EdgeKey::of(board.hits().edges.relation(line)), None));
            }
            return match hit {
                Some(id) => {
                    self.sel.set([id]);
                    Some(Action::Edit(id))
                }
                // 建议线只走确认 / 拒绝，不写批注；其余可见语义线双击直接写批注 / 命名。线之外是区域的空地：飞过去。
                None => match edge_hit {
                    Some(line) => (board.hits().edges.relation(line).status != RelationStatus::Suggested).then(|| {
                        self.sel.set_edge(EdgeKey::of(board.hits().edges.relation(line)));
                        Action::Note(line.clone())
                    }),
                    // 看得清卡的缩放（卡片级）：空白处新建一张卡落在双击处；远看（标签级）：区域的空地飞过去装下它，别处不动。
                    None if board.lod() == Lod::Card => Some(Action::New(view.to_world(p))),
                    None => board.index().region_at(pf).map(Action::Fit),
                },
            };
        }
        self.last_click = Some((at, p));
        let pick_edge = edge_hit
            .filter(|l| board.hits().edges.relation(l).status != RelationStatus::Suggested)
            .map(|l| EdgeKey::of(board.hits().edges.relation(l)));
        // 单击时展开的框整块都是它自己（hit.rs 头注）：卡、线和把手都没按到，按在框身空处也是这块框。
        let card_hit = hit;
        let hit = hit.or_else(|| board.index().region_at(pf).filter(|_| handle.is_none() && pick_edge.is_none()));
        // 日历、时间线的画面空处（上面没有卡、名字和线的把手）：这一下拖是翻页，比拖整框、平移优先；没拖照旧是单击。
        let pager = (card_hit.is_none() && handle.is_none() && !mods.shift).then(|| board.hits().pager_at(pf)).flatten();
        // 按在任意卡或区域名上可直接拖动（未选中时拖起即单选该卡，避免"先选再拖"导致拖不动或误触发双击）；
        // 按在展开框的空白处仍是平移 / 框选（已选中该框时才整框拖动）。
        self.gesture = match hit {
            Some(id) if pager.is_none() && (self.sel.contains(&id) || card_hit.is_some()) => {
                if !self.sel.contains(&id) && !mods.shift {
                    self.sel.set([id]);
                }
                let link = (!mods.shift && name.is_none()).then(|| board.hits().link_at(pf)).flatten();
                self.drag(id, p, board, view, locked, name == Some(id), link)
            }
            None if handle.is_some() => {
                let line = handle.expect("刚判断过");
                let world = |q: Point| view.to_world(q.map(f64::from));
                let (through, at) = (world(line.through), view.to_world(p));
                Gesture::Bend { key: EdgeKey::of(board.hits().edges.relation(line)), ends: line.ends.map(world), grab: [through[0] - at[0], through[1] - at[1]], start: p, now: p, moved: false }
            }
            pick if mods.shift => Gesture::Marquee { start: p, now: p, moved: false, base: self.sel.cards().clone(), pick, pick_edge: None, additive: true },
            pick if self.drag_marquee && pager.is_none() => Gesture::Marquee { start: p, now: p, moved: false, base: HashSet::new(), pick, pick_edge, additive: false },
            pick => Gesture::Pan { start: p, last: p, moved: false, pick, pick_edge, pager },
        };
        None
    }

    /// 按在选中的卡、框上起手拖动：只拖一张时吸别的卡，按下这一刻把它们的外框抄进缓冲（屏上画出来的那些）。
    #[allow(clippy::too_many_arguments)]
    fn drag(&mut self, id: Id, p: [f64; 2], board: &Board, view: &Viewport, locked: &dyn Fn(Id) -> bool, named: bool, link: Option<Id>) -> Gesture {
        self.others.clear();
        if self.sel.cards().len() == 1 {
            self.others.extend(board.index().cards().filter(|(o, _)| *o != id).map(|(_, r)| world(view, r)));
        }
        let from = board.index().bounds(self.sel.cards()).map(|r| world(view, r));
        let still = self.sel.cards().iter().any(|&i| locked(i));
        self.lift = None;
        Gesture::Drag { start: p, now: p, grip: view.to_world(p), id, moved: false, from, still, named, link }
    }

    /// 正编辑的卡上长按够久（edit_press.rs）：从指针此刻的位置起手拖这张卡。这一下不是点击，不进双击计数。
    pub fn carry(&mut self, id: Id, p: [f64; 2], board: &Board, view: &Viewport, rule: &EditRule, locked: &dyn Fn(Id) -> bool) {
        self.mods = Mods::default();
        (self.slop, self.tol, self.grid) = (rule.slop * view.dpr, rule.snap, rule.grid);
        self.last_click = None;
        if !self.sel.contains(&id) {
            self.sel.set([id]);
        }
        self.gesture = self.drag(id, p, board, view, locked, false, None);
    }

    /// 按在视图里的一行上（rect 是那张卡画出来的屏幕矩形）：可能是点开它，也可能拖到别处（视图的格、列、四象限）。
    pub fn press_row(&mut self, node: Id, rect: Rect, p: [f64; 2]) {
        self.last_click = None;
        let c = [f64::from(rect[0] + rect[2]) / 2.0, f64::from(rect[1] + rect[3]) / 2.0];
        self.gesture = Gesture::Row { node, grab: [c[0] - p[0], c[1] - p[1]], start: p, now: p, moved: false };
    }

    /// 鼠标移动。返回白板该平移多少（屏幕像素；拖空白处时才有）。
    pub fn moved(&mut self, p: [f64; 2], mods: Mods, board: &Board) -> Option<[f64; 2]> {
        self.mods = mods;
        let slop = self.slop;
        match &mut self.gesture {
            Gesture::Idle => {}
            Gesture::Pan { start, last, moved, pager, .. } => {
                let d = [p[0] - last[0], p[1] - last[1]];
                *last = p;
                *moved |= dist(*start, p) > slop;
                return pager.is_none().then_some(d);
            }
            Gesture::Link { now, .. } => *now = p,
            Gesture::Drag { start, now, moved, .. } | Gesture::Resize { start, now, moved, .. } | Gesture::Bend { start, now, moved, .. } | Gesture::Row { start, now, moved, .. } => {
                *now = p;
                *moved |= dist(*start, p) > slop;
            }
            Gesture::Marquee { start, now, moved, base, .. } => {
                *now = p;
                *moved |= dist(*start, p) > slop;
                if *moved {
                    let r = [start[0], start[1], p[0], p[1]].map(|v| v as f32);
                    // 原地重填（不新建集合）：拖动中每次移动都要算。
                    self.sel.set(base.iter().copied().chain(board.index().pick(r)));
                }
            }
        }
        None
    }

    /// 改大小此刻的样子：（那张卡，按下时的外框，现在的外框），都是世界单位。
    fn sized(&self, view: &Viewport) -> Option<(&Grab, Box2, Box2)> {
        let Gesture::Resize { grab, rect, handle, min, now, moved: true, .. } = &self.gesture else { return None };
        let how = snap::Resize { ratio: grab.set == Handles::Corners || self.mods.shift, centre: self.mods.alt, min: *min, step: self.grid };
        Some((grab, *rect, snap::resize(*rect, *handle, view.to_world(*now), how)))
    }

    pub fn release(&mut self, mods: Mods, view: &Viewport) -> Option<Action> {
        self.mods = mods;
        if let Some((g, from, to)) = self.sized(view) {
            let (c0, c1) = (centre(from), centre(to));
            let delta = [c1[0] - c0[0], c1[1] - c0[1]];
            let size = [(to[2] - to[0]) * g.k, (to[3] - to[1]) * g.k];
            let (id, k) = (g.id, g.k);
            self.last_handle = None;
            self.gesture = Gesture::Idle;
            return Some(Action::Resize { id, shift: delta.map(|v| v * k), drag: delta, size });
        }
        let offset = self.drag_offset(view);
        match std::mem::replace(&mut self.gesture, Gesture::Idle) {
            // 第二次按下仍可直接拖。只有松手确认没有拖动时，才还原自动大小。
            Gesture::Resize { grab, moved: false, reset: true, .. } => {
                self.last_handle = None;
                Some(Action::AutoSize(grab.id))
            }
            // 单击（没拖）：点在连线上就选中它；点在没选中的卡、框上就只选中它；点空白处清掉选中。
            Gesture::Pan { moved: false, pick: None, pick_edge: Some(edge), .. } => {
                self.sel.set_edge(edge);
                None
            }
            Gesture::Pan { moved: false, pick, last, .. } => {
                self.sel.set(pick);
                Some(Action::Tap(view.to_world(last)))
            }
            // 没拖过阈值：Shift 加减选保持原选区；普通空白左键单击选中目标（或清掉选中）并报 Tap。
            Gesture::Marquee { start, now, moved, base, pick, pick_edge, additive } if !moved || dist(start, now) <= self.slop => {
                if additive {
                    self.sel.set(base);
                    if let Some(id) = pick {
                        self.sel.toggle(id);
                    }
                    None
                } else if pick.is_none() && let Some(edge) = pick_edge {
                    self.sel.set_edge(edge);
                    None
                } else {
                    self.sel.set(pick);
                    Some(Action::Tap(view.to_world(now)))
                }
            }
            Gesture::Pan { moved: true, pager: Some(view), start, last, .. } => Some(Action::Swipe(view, [(last[0] - start[0]) as f32, (last[1] - start[1]) as f32])),
            Gesture::Link { from, now, .. } => Some(Action::Link(from, now)),
            Gesture::Bend { key, ends, grab, now, moved: true, .. } => {
                let (f, p) = (|q: [f64; 2]| q.map(|v| v as f32), through(view, now, grab));
                Some(Action::Bend(key, Some((Bend::offset(f(ends[0]), f(ends[1]), f(p)), p))))
            }
            Gesture::Bend { key, moved: false, .. } => {
                self.sel.set_edge(key);
                None
            }
            Gesture::Drag { moved: true, still: false, .. } => offset.map(|d| Action::Move(self.sel.cards().clone(), d)),
            Gesture::Row { node, grab, now, moved, .. } => Some(Action::Row(node, moved.then_some([now[0] + grab[0], now[1] + grab[1]]))),
            Gesture::Drag { id, moved: false, named, link, .. } => {
                if mods.shift {
                    self.sel.toggle(id);
                    return None;
                }
                self.sel.set([id]);
                if let Some(target) = link {
                    self.last_click = None;
                    return Some(Action::JumpLink(target));
                }
                named.then(|| self.fly_to(id))
            }
            _ => None,
        }
    }

    /// 点区域名：飞过去。镜头一动，紧接着的第二下落在别处，位置比不上了，所以改记 `flown`：第二下还按在这个名字上就算双击（改名）。
    fn fly_to(&mut self, region: Id) -> Action {
        self.flown = self.last_click.take().map(|(t, _)| (t, region));
        Action::Fit(region)
    }

    /// 拖动预览要用的 `lifted`：第一帧算（drawn：白板此刻画的那份快照），之后读缓存。
    pub fn lift(&mut self, drawn: Option<&Snapshot>) {
        if self.lift.is_none()
            && let Some(snap) = drawn
        {
            self.lift = Some(kb_layout::space::lifted(snap, self.sel.cards()));
        }
    }

    /// 拖动预览里真正被拖的卡；没有快照可算时就是整个选中。
    pub fn lifted(&self) -> &HashSet<Id> {
        self.lift.as_ref().unwrap_or(self.sel.cards())
    }

    /// 拖动中选中卡片的预览偏移（世界单位，已吸好）；没在拖就是 None。预览、松手写入、对齐线都从这里取。
    pub fn drag_offset(&self, view: &Viewport) -> Option<[f64; 2]> {
        self.carried(view).map(|(d, _)| d)
    }

    /// 拖动此刻的位移和吸附：每次按此刻的视口现算，不缓存（缓存会在拖动中缩放、平移后过时）。
    fn carried(&self, view: &Viewport) -> Option<([f64; 2], Snapped)> {
        let Gesture::Drag { moved: true, still: false, now, grip, from, .. } = self.gesture else { return None };
        let d = carry(view, grip, now);
        let Some(r) = from else { return Some((d, Snapped::default())) };
        let at = [r[0] + d[0], r[1] + d[1], r[2] + d[0], r[3] + d[1]];
        let s = snap::drag(at, self.others.iter(), self.tol * view.dpr / view.scale(), self.grid);
        Some(([d[0] + s.nudge[0], d[1] + s.nudge[1]], s))
    }

    /// 手势进行中指针的样子（按下还没拖动的不算，点一下不闪握拳）。
    pub fn held_cursor(&self) -> Option<kb_ui::Cursor> {
        use kb_ui::Cursor;
        match self.gesture {
            Gesture::Pan { moved: true, .. } | Gesture::Drag { moved: true, still: false, .. } | Gesture::Row { moved: true, .. } => Some(Cursor::Grabbing),
            // 弯线的把手一按就是抓住了；改大小由调用方换成对应方向的双箭头。
            Gesture::Bend { .. } | Gesture::Resize { .. } => Some(Cursor::Grabbing),
            Gesture::Link { .. } => Some(Cursor::Cross),
            Gesture::Marquee { .. } => Some(Cursor::Arrow),
            _ => None,
        }
    }

    /// 正拖着的视图行和它在屏幕上挪了多少（白板把那张卡画在手底下）。
    pub fn row_lift(&self) -> Option<(Id, Point)> {
        match self.gesture {
            Gesture::Row { node, start, now, moved: true, .. } => Some((node, [(now[0] - start[0]) as f32, (now[1] - start[1]) as f32])),
            _ => None,
        }
    }

    /// 改大小的预览：（那张卡的集合，中心挪了多少（世界），那张卡和新尺寸（局部））。
    pub fn sizing(&self, view: &Viewport) -> Option<(&HashSet<Id>, [f64; 2], (Id, [f64; 2]))> {
        let (g, from, to) = self.sized(view)?;
        let (c0, c1) = (centre(from), centre(to));
        Some((&self.one, [c1[0] - c0[0], c1[1] - c0[1]], (g.id, [(to[2] - to[0]) * g.k, (to[3] - to[1]) * g.k])))
    }

    /// 这一帧的编辑记号：框选框、手柄（只选中一张能改大小的卡、没在拖时；指针不在那张卡上就收起，改大小中一直在）、对齐线、改大小的小签。
    pub fn marks(&self, view: &Viewport, grab: Option<Grab>, cursor: Option<[f64; 2]>, rule: &EditRule, dpr: f32) -> Marks {
        let mut m = Marks { marquee: self.marquee(), ..Marks::default() };
        if let Some((g, _, to)) = self.sized(view) {
            m.handles = Some((screen(view, to), g.set));
            let size = [(to[2] - to[0]) * g.k, (to[3] - to[1]) * g.k];
            m.pill = cursor.map(|p| (p.map(|v| v as f32), size.map(|v| v.round().max(0.0) as u32)));
            return m;
        }
        match &self.gesture {
            Gesture::Drag { .. } => {
                for (slot, g) in m.guides.iter_mut().zip(self.carried(view).map_or([None; 2], |(_, s)| s.guides)) {
                    *slot = g.map(|g| {
                        let (a, b) = if g.axis == 0 { ([g.at, g.span[0]], [g.at, g.span[1]]) } else { ([g.span[0], g.at], [g.span[1], g.at]) };
                        [view.to_screen(a).map(|v| v as f32), view.to_screen(b).map(|v| v as f32)]
                    });
                }
            }
            Gesture::Resize { .. } => m.handles = grab.map(|g| (g.rect, g.set)),
            Gesture::Idle => m.handles = grab.filter(|g| cursor.is_some_and(|p| marks::hovering(g.rect, p.map(|v| v as f32), rule, dpr))).map(|g| (g.rect, g.set)),
            _ => {}
        }
        m
    }

    /// 指针指着（或正拖着）哪个手柄：窗口按它换指针形状。
    pub fn handle(&self, grab: Option<Grab>, cursor: Option<[f64; 2]>, rule: &EditRule, dpr: f32) -> Option<[i8; 2]> {
        match &self.gesture {
            Gesture::Resize { handle, .. } => Some(*handle),
            Gesture::Idle => {
                let g = grab?;
                marks::handle_at(g.rect, g.set, cursor?.map(|v| v as f32), rule, dpr)
            }
            _ => None,
        }
    }

    /// 正在从连接点拖线时的预览：起点每帧按源卡此刻在屏上的矩形重算，缩放平移时紧跟卡片。
    pub fn link(&self, board: &Board) -> Option<Link> {
        match self.gesture {
            Gesture::Link { from, side, start, now } => {
                let live = board.index().rect(from).map_or(start.map(|v| v as f32), |r| kb_scene::anchor::points(r, 0.0)[side]);
                Some(Link { start: live, to: now.map(|v| v as f32) })
            }
            _ => None,
        }
    }

    /// 正在拖弯的线和把手现在的屏幕位置（预览）；按下还没动时不算，线照旧。
    pub fn bend(&self, view: &Viewport) -> Option<(&EdgeKey, Point)> {
        match &self.gesture {
            Gesture::Bend { key, grab, now, moved: true, .. } => Some((key, view.to_screen(through(view, *now, *grab)).map(|v| v as f32))),
            _ => None,
        }
    }

    /// 框选的矩形。
    pub fn marquee(&self) -> Option<Rect> {
        match self.gesture {
            Gesture::Marquee { start, now, moved: true, .. } => Some([start[0].min(now[0]), start[1].min(now[1]), start[0].max(now[0]), start[1].max(now[1])].map(|v| v as f32)),
            _ => None,
        }
    }

    /// 正在拖动、框选、平移、改大小（此时不算悬停）。
    /// 窗口失焦或中断手势：清掉进行中的拖动/缩放/拉线态，防止卡死。
    pub fn cancel(&mut self) {
        self.gesture = Gesture::Idle;
        self.last_handle = None;
        self.lift = None;
        self.one.clear();
    }

    pub fn busy(&self) -> bool {
        !matches!(self.gesture, Gesture::Idle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 按下点 → 移动 → 落点：卡的落点 = 指针此刻的世界坐标 − 抓取偏移，不同缩放、不同 DPI，拖动中相机又缩放、平移过也一样。
    #[test]
    fn drop_lands_under_the_pointer() {
        for (zoom, dpr) in [(1.0, 1.0), (0.37, 1.5), (2.4, 2.0), (0.8, 1.25)] {
            let mut view = Viewport { pan: [120.0, -40.0], zoom, dpr, size: [1600.0, 900.0] };
            let card = [310.0, 95.0];
            let press = view.to_screen([card[0] - 23.0, card[1] + 11.0]);
            let grip = view.to_world(press);
            let held = [card[0] - grip[0], card[1] - grip[1]];
            // 拖动中：滚轮绕指针缩放、触控板平移。
            view.zoom_at([700.0, 300.0], 1.7, [0.05, 8.0]);
            view.pan = [view.pan[0] + 55.0, view.pan[1] - 18.0];
            let now = [905.0, 512.0];
            let d = carry(&view, grip, now);
            let landed = [card[0] + d[0], card[1] + d[1]];
            let w = view.to_world(now);
            for a in 0..2 {
                assert!((landed[a] - (w[a] + held[a])).abs() < 1e-9, "zoom {zoom} dpr {dpr}: {landed:?}");
            }
        }
    }

    #[test]
    fn drag_marquee_click_clears_and_drag_selects_cards() {
        let mut snap = Snapshot::default();
        let region_id = Id(1);
        snap.regions.insert(region_id, kb_domain::Region { id: region_id, name: "main".into(), bounds: [0.0; 4], style: None, page: None });
        let node = kb_domain::Node { id: Id(10), title: "A".into(), kind: "note".into(), status: kb_domain::Status::Confirmed, body: String::new(), aliases: Vec::new() };
        let inst = kb_domain::Instance { id: Id(100), node: Id(10), region: region_id, parent: None, pos: [0.0, 0.0], size: Some([200.0, 120.0]), style: None, pad: None, z: None };
        snap.nodes.insert(Id(10), node);
        snap.instances.push(inst);
        let snap = std::sync::Arc::new(snap);
        let theme = kb_theme::load(&[]).expect("内置主题");
        let cfg = kb_scene::space::Config { geometry: kb_layout::space::Geometry { slot: [260.0, 240.0], pad: 40.0, scale: 1.0, pads: [24.0, 64.0], title_band: 0.1, title_max: 0.25 }, lines: 3 };
        let mut board = Board::new(cfg);
        let view = Viewport { pan: [500.0, 400.0], zoom: 1.0, dpr: 1.0, size: [1000.0, 800.0] };
        let empty = HashSet::new();
        let ui = kb_scene::Ui { selected: &empty, ..kb_scene::Ui::default() };
        let _ = board.frame(&snap, &view, None, &theme, &ui, 1.0);

        let mut g = Interact::new();
        g.drag_marquee = true;
        g.sel.set([Id(100)]);
        let blank = [100.0, 100.0];
        let t0 = Instant::now();
        // 单击空白处（未拖过阈值）：清空选中并产生 Action::Tap。
        assert!(g.press(blank, Mods::default(), &board, &view, t0, None, &|_| false, &theme.edit, false).is_none());
        let act = g.release(Mods::default(), &view);
        assert!(matches!(act, Some(Action::Tap(_))));
        assert!(g.sel.cards().is_empty());

        // 从空白处拖过卡片区域：框选命中卡片 Id(100)。
        let t1 = t0 + Duration::from_secs(1);
        assert!(g.press([350.0, 280.0], Mods::default(), &board, &view, t1, None, &|_| false, &theme.edit, false).is_none());
        assert!(g.moved([650.0, 520.0], Mods::default(), &board).is_none());
        assert!(g.sel.contains(&Id(100)));
        assert!(g.marquee().is_some());
        assert!(g.release(Mods::default(), &view).is_none());
        assert!(g.sel.contains(&Id(100)));
    }
}
