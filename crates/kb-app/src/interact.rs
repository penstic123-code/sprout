//! 画布上的鼠标手势：单击选中、Shift 多选、拖动卡片、空白处框选、双击、拖线的把手弯线。
//! 只管手势和选中状态，不画、不写库：松手时把"该做什么"交给调用方（Action）。
//! 拖动松手后、快照回来前的乐观偏移（settle）也归这里：它是拖动的尾巴，和拖动预览走同一个出口。
//! 命中查询问白板（R 树）。位置都是屏幕物理像素。

use std::{collections::HashSet, time::{Duration, Instant}};

use kb_domain::{Bend, Id, RelationStatus};
use kb_theme::Lod;
use kb_scene::{Board, Viewport, draw::{Point, Rect}, edge_hit::{EdgeKey, EdgeLine}, ui::Link};

/// 两次按下算双击的最大间隔（和 Windows 默认的双击时间一致）和最大位移（物理像素）。
const DOUBLE_CLICK: Duration = Duration::from_millis(500);
const DOUBLE_SLOP: f64 = 6.0;
/// 按下后移动超过这么远才算拖动，免得手抖把单击变成拖动。
const DRAG_SLOP: f64 = 4.0;

pub enum Action {
    /// 把选中的实例平移 delta（世界单位）。
    Move(HashSet<Id>, [f64; 2]),
    /// 空白处双击：在这个世界位置建卡。
    Create([f64; 2]),
    /// 双击某张卡：编辑它。
    Edit(Id),
    /// 双击一条线：写它的批注。
    Note(EdgeLine),
    /// 从某张卡的连接点拖线，在这个屏幕位置松手：连到那里的卡（谁能连由窗口判断）。
    Link(Id, [f64; 2]),
    /// 拖线的把手松手：这条线弯成 at（弦上的 [沿弦, 离弦]，kb_domain::Bend）；双击弯过的线的把手是 None，回到自动走线。
    Bend(EdgeKey, Option<[f32; 2]>),
}

enum Gesture {
    Idle,
    /// 按在卡片上。collapse：按下时这张已经在多选里，没拖动就松手的话选中收窄到它（Shift 则取消它）。
    Drag { start: [f64; 2], now: [f64; 2], id: Id, collapse: bool, moved: bool },
    Marquee { start: [f64; 2], now: [f64; 2], base: HashSet<Id> },
    /// 按在连接点上：从 from 卡的 start（屏幕上的连接点）拖出一条线。
    Link { from: Id, start: [f64; 2], now: [f64; 2] },
    /// 按在线的把手上。ends 是两头卡片的中心（弯法的弦），grab 是曲线中点减去按下处，都是世界坐标：
    /// 拖动中滚轮缩放、相机移动都不影响结果。曲线中点跟着鼠标平移（把手可能让开了批注，不在中点上）。start、now 是鼠标的屏幕位置。
    Bend { key: EdgeKey, ends: [[f64; 2]; 2], grab: [f64; 2], start: [f64; 2], now: [f64; 2], moved: bool },
}

pub struct Interact {
    gesture: Gesture,
    pub selected: HashSet<Id>,
    last_click: Option<(Instant, [f64; 2])>,
    /// 拖动松手、move 发出去后，这些卡按这个偏移画，直到白板画上新快照（调用方 `settled`）。
    settle: Option<(HashSet<Id>, [f64; 2])>,
}

/// 拖弯时曲线中点此刻的世界位置：鼠标换到世界坐标再加上按下时的 grab。
fn through(view: &Viewport, now: [f64; 2], grab: [f64; 2]) -> [f64; 2] {
    let w = view.to_world(now);
    [w[0] + grab[0], w[1] + grab[1]]
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Interact {
    pub fn new() -> Self {
        Self { gesture: Gesture::Idle, selected: HashSet::new(), last_click: None, settle: None }
    }

    pub fn press(&mut self, p: [f64; 2], shift: bool, board: &Board, view: &Viewport, at: Instant) -> Option<Action> {
        let pf = p.map(|v| v as f32);
        // 按在连接点上：开始拖线（不选中、不算点击）。
        if let Some((from, at)) = board.anchor_at(pf) {
            self.last_click = None;
            self.gesture = Gesture::Link { from, start: at.map(|v| v as f64), now: p };
            return None;
        }
        let hit = board.top(pf);
        // 线的把手在卡外才算（线压在卡下面）。
        let handle = board.handle_at(pf).filter(|_| hit.is_none() && board.lod() == Lod::Card);
        if self.last_click.take().is_some_and(|(t, q)| at - t <= DOUBLE_CLICK && dist(p, q) <= DOUBLE_SLOP) {
            self.gesture = Gesture::Idle;
            // 双击弯过的线的把手：回到自动走线。没弯过的线上双击照旧写批注。
            if let Some(line) = handle.filter(|l| l.bent) {
                return Some(Action::Bend(EdgeKey::of(board.relation(line)), None));
            }
            return Some(match hit {
                Some(id) => {
                    self.selected = HashSet::from([id]);
                    Action::Edit(id)
                }
                // 只有卡片级才有批注；建议线只走确认 / 拒绝，不写批注。
                None => match board.edge_at(pf).filter(|l| board.lod() == Lod::Card && board.relation(l).status != RelationStatus::Suggested) {
                    Some(line) => Action::Note(line.clone()),
                    None => Action::Create(view.to_world(p)),
                },
            });
        }
        self.last_click = Some((at, p));
        self.gesture = match hit {
            Some(id) => {
                let collapse = self.selected.contains(&id);
                if !collapse {
                    if !shift {
                        self.selected.clear();
                    }
                    self.selected.insert(id);
                }
                Gesture::Drag { start: p, now: p, id, collapse, moved: false }
            }
            None if handle.is_some() => {
                let line = handle.expect("刚判断过");
                let world = |q: Point| view.to_world(q.map(f64::from));
                let (through, at) = (world(line.through), view.to_world(p));
                Gesture::Bend { key: EdgeKey::of(board.relation(line)), ends: line.ends.map(world), grab: [through[0] - at[0], through[1] - at[1]], start: p, now: p, moved: false }
            }
            None => {
                let base = if shift { self.selected.clone() } else { HashSet::new() };
                self.selected = base.clone();
                Gesture::Marquee { start: p, now: p, base }
            }
        };
        None
    }

    /// 放掉这一下按下的手势（拖动、框选都不开始）：选中已经记下，树状图里只许点选和双击。
    pub fn hold(&mut self) {
        self.gesture = Gesture::Idle;
    }

    pub fn moved(&mut self, p: [f64; 2], board: &Board) {
        match &mut self.gesture {
            Gesture::Idle => {}
            Gesture::Drag { start, now, moved, .. } => {
                *now = p;
                *moved |= dist(*start, p) > DRAG_SLOP;
            }
            Gesture::Link { now, .. } => *now = p,
            Gesture::Bend { start, now, moved, .. } => {
                *now = p;
                *moved |= dist(*start, p) > DRAG_SLOP;
            }
            Gesture::Marquee { start, now, base } => {
                *now = p;
                let r = [start[0], start[1], p[0], p[1]].map(|v| v as f32);
                self.selected = base.iter().copied().chain(board.within(r)).collect();
            }
        }
    }

    pub fn release(&mut self, shift: bool, view: &Viewport) -> Option<Action> {
        match std::mem::replace(&mut self.gesture, Gesture::Idle) {
            Gesture::Link { from, now, .. } => Some(Action::Link(from, now)),
            Gesture::Bend { key, ends, grab, now, moved: true, .. } => {
                let f = |q: [f64; 2]| q.map(|v| v as f32);
                Some(Action::Bend(key, Some(Bend::offset(f(ends[0]), f(ends[1]), f(through(view, now, grab))))))
            }
            Gesture::Drag { moved: true, start, now, .. } => {
                let s = view.scale();
                Some(Action::Move(self.selected.clone(), [(now[0] - start[0]) / s, (now[1] - start[1]) / s]))
            }
            Gesture::Drag { id, collapse: true, .. } => {
                if shift {
                    self.selected.remove(&id);
                } else {
                    self.selected = HashSet::from([id]);
                }
                None
            }
            _ => None,
        }
    }

    /// 拖动中选中卡片的预览偏移（世界单位）；没在拖就是 None。
    pub fn drag_offset(&self, view: &Viewport) -> Option<[f64; 2]> {
        match self.gesture {
            Gesture::Drag { moved: true, start, now, .. } => {
                let s = view.scale();
                Some([(now[0] - start[0]) / s, (now[1] - start[1]) / s])
            }
            _ => None,
        }
    }

    /// 松手发出了 move：快照回来前这些卡按 delta 画。
    pub fn settle(&mut self, ids: HashSet<Id>, delta: [f64; 2]) {
        self.settle = Some((ids, delta));
    }

    /// 白板画上了 move 之后的快照：不再按乐观偏移画。
    pub fn settled(&mut self) {
        self.settle = None;
    }

    /// 松手后还在等快照的那批卡和偏移。
    pub fn settling(&self) -> Option<(&HashSet<Id>, [f64; 2])> {
        self.settle.as_ref().map(|(ids, d)| (ids, *d))
    }

    /// 正在从连接点拖线时的预览。
    pub fn link(&self) -> Option<Link> {
        match self.gesture {
            Gesture::Link { start, now, .. } => Some(Link { start: start.map(|v| v as f32), to: now.map(|v| v as f32) }),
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

    pub fn marquee(&self) -> Option<Rect> {
        match self.gesture {
            Gesture::Marquee { start, now, .. } => Some([start[0].min(now[0]), start[1].min(now[1]), start[0].max(now[0]), start[1].max(now[1])].map(|v| v as f32)),
            _ => None,
        }
    }

    /// 正在拖动或框选（此时不算悬停）。
    pub fn busy(&self) -> bool {
        !matches!(self.gesture, Gesture::Idle)
    }
}
