//! 白板这一帧：快照 + 视口 + 主题 → 绘制清单。
//! 每个节点每帧算出"目标样式"（级别、类型、区域、悬停……合并出来的），交给 kb-motion 过渡；
//! 级别切换、悬停、换主题都只是目标变了，没有各自的动画代码（design/visual.md）。
//! 和数据量成正比的（逐个合并样式、建 R 树、解析内容）都在裁剪缓存的重建里（cull.rs）：
//! `Board::new` 当场重建（离屏截图），`background` 之后交给调用方在后台线程上跑（`take_job` / `install`），
//! 没做好之前照旧画上一份缓存和它的快照。

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use kb_domain::{Id, RelationKind, RelationStatus, Snapshot, Status};
use kb_motion::Motion;
use kb_theme::{Lod, NodeStyle, Theme};

use crate::{
    budget::{self, Candidate},
    cull::{Cull, Ends, Job, Key},
    draw::{DrawList, Point, Rect},
    edge::{self, End, Route},
    edge_hit::{self, Suggestion},
    components::{self, BuildCx},
    hit, ink, lod,
    map::{self, Labels},
    node::{self, NodeView},
    looks::{Looks, look},
    paper,
    pencil::Pen,
    ui::{EditBox, Ui},
    viewport::Viewport,
};

pub struct Board {
    lod: Lod,
    /// 地图上哪一层是"上层"（design/visual.md「按层级显示和地图文字」）。
    upper: usize,
    labels: Labels,
    hovered: Option<Id>,
    motion: Motion<NodeStyle>,
    /// 聚焦时每个实例相对快照位置的偏移（世界单位），走 kb-motion，进出聚焦都是平滑移动。
    shift: Motion<[f32; 2]>,
    /// 上一帧每个实例画在哪（命中检测用）。
    index: hit::Index,
    /// 笔迹（含空间索引）。
    ink: ink::Layer,
    /// 上一帧画出来的建议线（悬停出确认 / 拒绝按钮用）。
    suggestions: edge_hit::Lines,
    /// 上一帧组件里引用了卡的地方（屏幕矩形 + 节点 id）：点关系白板里的节点聚焦那张卡用。
    pills: Vec<(Rect, Id)>,
    /// 视口裁剪的缓存（cull.rs）和它的快照：画的就是这份。
    cull: Option<Arc<Cull>>,
    /// 最近要过的缓存键：和它一样就不再要。
    asked: Option<Key>,
    /// 后台模式下等调用方拿走的重建。
    job: Option<Job>,
    /// false：重建当场做（离屏截图要一帧就是完整画面）；true：交给调用方的后台线程。
    background: bool,
    /// 送给后台重建用的主题（换主题时复制一份）。
    theme: Option<Arc<Theme>>,
    /// 上一帧节点的最大半径（屏幕像素）：换级别过渡中裁剪框按两级里大的放。
    reach: f32,
    /// 上一帧聚焦的是哪一圈（成员的指纹）：变了的这一帧样式按 [motion] focus 过渡。
    focus_key: Option<u64>,
    /// 最近一次聚焦的那一圈（实例 id）：退出后它们还在回位，照样走完整路径。
    ring: Vec<Id>,
}

pub struct Frame {
    pub list: DrawList,
    /// 正在编辑的卡片这一帧的位置（它在视野外就没有）。
    pub edit: Option<EditBox>,
    /// 还有过渡在跑：调用方继续请求重绘；否则静止不刷新。
    pub animating: bool,
}

impl Board {
    pub fn new(theme: &Theme, zoom: f64) -> Self {
        Self {
            lod: lod::level(zoom, &theme.lod, Lod::Dot),
            upper: lod::step(zoom, &theme.map.enter, theme.map.hysteresis, 0),
            labels: Labels::default(),
            hovered: None,
            motion: Motion::default(),
            shift: Motion::default(),
            index: hit::Index::default(),
            suggestions: edge_hit::Lines::default(),
            pills: Vec::new(),
            ink: ink::Layer::default(),
            focus_key: None,
            ring: Vec::new(),
            cull: None,
            asked: None,
            job: None,
            background: false,
            theme: None,
            reach: 0.0,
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

    /// 屏幕点下最上面的实例（按上一帧画的位置）。
    pub fn top(&self, p: Point) -> Option<Id> {
        self.index.top(p)
    }

    /// 屏幕点下组件里引用的那张卡的节点 id（按上一帧画的位置，后画的在上面）。
    pub fn pill_at(&self, p: Point) -> Option<Id> {
        self.pills.iter().rev().find(|(r, _)| p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]).map(|(_, id)| *id)
    }

    /// 屏幕点附近的建议线（按上一帧画的位置）。
    pub fn suggestion_at(&self, p: Point) -> Option<&Suggestion> {
        self.suggestions.near(p)
    }

    /// 上一帧画出来的全部建议线（截图找悬停位置用）。
    pub fn suggestion_lines(&self) -> &[Suggestion] {
        &self.suggestions.lines
    }

    /// 世界点附近的笔迹（橡皮擦）。
    pub fn strokes_near(&self, p: [f64; 2], r: f64) -> Vec<Id> {
        self.ink.near(p, r)
    }

    /// 和屏幕框重叠的实例。
    pub fn within(&self, r: Rect) -> Vec<Id> {
        self.index.within(r)
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.motion.reduced = on;
        self.shift.reduced = on;
    }

    /// ui：界面的临时状态（悬停、选中、拖动预览、框选、编辑）。now：秒。
    /// snap 是最新的快照：缓存按它重建，做好之前画的是缓存里那份。
    pub fn frame(&mut self, snap: &Arc<Snapshot>, view: &Viewport, theme: &Theme, ui: &Ui, now: f64) -> Frame {
        let level = lod::level(view.zoom, &theme.lod, self.lod);
        let lod_changed = level != self.lod;
        self.lod = level;
        let upper = lod::step(view.zoom, &theme.map.enter, theme.map.hysteresis, self.upper);
        let upper_changed = upper != self.upper;
        self.upper = upper;
        let levels = theme.map.levels as usize;
        let hovered = ui.cursor.and_then(|p| self.index.top(p));
        let hover_changed = [self.hovered, hovered];
        self.hovered = hovered;
        let focus_key = ui.focus.map(|f| f.at.keys().fold(f.at.len() as u64, |h, k| h ^ k.seed()));
        let focus_changed = focus_key != self.focus_key;
        self.focus_key = focus_key;
        if focus_changed && let Some(f) = ui.focus {
            self.ring = f.at.keys().copied().collect();
        }
        let want = (theme.version, snap.rev, level, upper, focus_key);
        if self.cull.as_ref().map(|c| c.key) != Some(want) && self.asked != Some(want) {
            let theme_arc = match &self.theme {
                Some(t) if t.version == theme.version => t.clone(),
                _ => self.theme.insert(Arc::new(theme.clone())).clone(),
            };
            let focus = ui.focus.map(|f| f.at.keys().copied().collect());
            let job = Job { key: want, snap: snap.clone(), theme: theme_arc, focus, basis: self.cull.as_ref().map(|c| c.basis.clone()) };
            self.asked = Some(want);
            if self.background {
                self.job = Some(job);
            } else {
                self.cull = Some(Arc::new(job.run()));
            }
        }
        let waiting = self.cull.as_ref().map(|c| c.key) != self.asked;
        let (zoom, dpr) = (view.zoom as f32, view.dpr as f32);
        let screen = [0.0, 0.0, view.size[0] as f32, view.size[1] as f32];
        let mut items = Vec::new();
        let origin = view.to_screen([0.0, 0.0]).map(|v| v as f32);
        paper::paint(&mut items, &theme.global.texture, screen, origin, zoom, dpr);
        // 第一份缓存还没做好（刚打开）：先只画纸。
        let Some(cull) = self.cull.clone() else {
            return Frame { list: DrawList { background: theme.global.background.0, items }, edit: None, animating: true };
        };
        let (snap, basis) = (&*cull.snap, &*cull.basis);

        // 被拖动的实例按预览位置画，连线跟着走。聚焦时一圈实例移到临时位置（偏移走 kb-motion），其余淡出。
        let focus = ui.focus.map(|f| &f.at);
        let shift_spec = theme.transition("focus");
        // 不聚焦、偏移也都回到 0 时不逐个问 kb-motion：一万个实例每帧省一万次查表，表在 sweep 时清空。
        let shifting = focus.is_some() || !self.shift.rest(now, [0.0, 0.0]);
        let shift = &mut self.shift;
        let mut pos_of = |inst: &kb_domain::Instance| {
            let d = match ui.drag {
                Some((ids, d)) if ids.contains(&inst.id) => d,
                _ => [0.0, 0.0],
            };
            let s = if shifting {
                let target = focus.and_then(|f| f.get(&inst.id)).map_or([0.0, 0.0], |p| [(p[0] - inst.pos[0]) as f32, (p[1] - inst.pos[1]) as f32]);
                shift.drive(inst.id.seed(), target, shift_spec, now)
            } else {
                [0.0, 0.0]
            };
            view.to_screen([inst.pos[0] + d[0] + s[0] as f64, inst.pos[1] + d[1] + s[1] as f64]).map(|v| v as f32)
        };
        let paper_len = items.len();
        let focusing = focus.is_some();
        let deep_of = |node: Id| !map::visible(&basis.tree, node, upper, levels, focusing);
        // 走完整路径的实例按这一帧的级别和界面状态合并样式（缓存可能还是上一级的，kb-motion 的过渡盖住这点差别）。
        let mut looks = Looks::new();
        // 每个实例的中心和矩形（连线两头收到它边上，地名按它定位）：先按缓存的目标样式算，走完整路径的下面再盖掉。
        let styles = &cull.styles;
        let mut at: Vec<End> = cull
            .base
            .iter()
            .map(|b| {
                let s = &styles[b.look as usize];
                let center = view.to_screen(snap.instances[b.inst].pos).map(|v| v as f32);
                End { at: center, rect: node::rect(s, center, zoom, dpr), opacity: s.opacity }
            })
            .collect();
        // 走完整路径的实例：屏幕附近的（R 树按世界坐标查，框往外放一个节点的最大半径），加上选中、拖动、悬停的
        // （样式、位置和缓存的不同），聚焦进出时在移动的那一圈。按快照顺序画，叠放次序不变。
        let picked: Vec<usize> = {
            let reach = styles.iter().map(|s| node::reach(s, zoom, dpr)).fold(0.0, f32::max);
            // 换级别时样式还在从上一级过渡，按两级里大的放。
            let pad = (reach.max(self.reach) / dpr / zoom) as f64;
            self.reach = reach;
            let (lo, hi) = (view.to_world([0.0, 0.0]), view.to_world(view.size));
            let dragged = ui.drag.map(|(ids, _)| ids);
            // 聚焦进出时在移动的只有这一圈（退出后还在回位的是上一圈），屏外别的实例偏移一直是 0。
            let moving = if shifting { &self.ring[..] } else { &[] };
            let special = ui.selected.iter().chain(dragged.into_iter().flatten()).chain(hovered.iter()).chain(moving);
            let mut v: Vec<usize> = cull.within([lo[0] - pad, lo[1] - pad], [hi[0] + pad, hi[1] + pad]).collect();
            v.extend(special.filter_map(|id| cull.at.get(id).copied()));
            v.sort_unstable();
            v.dedup();
            v
        };

        // 节点。悬停的那个最后画，压在别人上面。
        let mut rects = Vec::with_capacity(picked.len());
        let mut solid = Vec::new();
        let mut top = Vec::new();
        let mut edit = None;
        for i in picked {
            let b = &cull.base[i];
            let inst = &snap.instances[b.inst];
            let node = &snap.nodes[&b.node];
            let key = inst.id.seed();
            let hover = hovered == Some(inst.id);
            let faded = focus.is_some_and(|f| !f.contains_key(&inst.id));
            // 聚焦时这一圈都带文字，不按地图层级缩成淡点。
            let deep = deep_of(node.id);
            let (target, skin, _) = look(&mut looks, theme, level, basis, inst, node, [hover, ui.selected.contains(&inst.id), deep, faded]);
            let mut view = NodeView {
                style: &target,
                skin,
                center: pos_of(inst),
                zoom,
                dpr,
                content: &basis.contents[&node.id],
                kind_name: theme.kind_name(&node.kind),
                font: &theme.global.font,
                font_mono: &theme.global.font_mono,
                pencil: &theme.pencil,
                doodles: &theme.doodle,
                journal: &theme.journal,
                misregister: theme.global.misregister,
                seed: key,
                editing: ui.editing == Some(inst.id),
            };
            // 按目标样式落在屏外的不过渡、不画、不进命中索引（kb-motion 在 sweep 时丢掉它，回到画面直接是目标值）。
            let on_screen = overlaps(view.rect(), screen);
            let style;
            if on_screen {
                let cause = if lod_changed {
                    "lod"
                } else if upper_changed {
                    "map"
                } else if focus_changed {
                    "focus"
                } else if hover_changed.contains(&Some(inst.id)) {
                    "hover"
                } else {
                    "default"
                };
                style = self.motion.drive(key, target, theme.transition(cause), now);
                view.style = &style;
            }
            let rect = view.rect();
            at[i] = End { at: view.center, rect, opacity: view.style.opacity };
            if on_screen && overlaps(rect, screen) {
                if view.editing {
                    edit = Some(view.edit_box());
                }
                view.paint(if hover { &mut top } else { &mut items });
                if !faded {
                    rects.push((inst.id, rect));
                }
                if !deep && !faded {
                    solid.push(rect);
                }
            }
        }
        // 淡出的卡不连线、不能点；聚焦中这一圈的实例盖过同一节点的别的实例（谁当端点在 cull.rs 定）。
        let ends = Ends { owner: &cull.owner, at: &at };
        // 组件（进度……）和卡片画在同一层，样子来自主题 [component.<kind>]。
        self.pills.clear();
        for c in snap.components.values() {
            let Some(kind) = components::find(&c.kind) else { continue };
            let k = zoom * dpr;
            let [w, h] = kind.size(theme).map(|v| v * k / 2.0);
            let at = view.to_screen(c.pos).map(|v| v as f32);
            let rect = [at[0] - w, at[1] - h, at[0] + w, at[1] + h];
            if overlaps(rect, screen) {
                let cx = BuildCx { theme, rect, k, dpr, seed: c.id.seed() };
                kind.build(&c.data, &cx, &mut items);
                self.pills.extend(kind.hits(&c.data, &cx));
            }
        }
        // 笔迹压在卡片上面；跟着卡的笔迹按成员现在的矩形（含拖动预览）重建。矩形就用连线端点那张表（at）：
        // 画了的卡是这一帧的真矩形，屏外的是按目标样式估的，按 id 查是 O(1)，不在界面线程逐个找。
        let member_at = |id: Id| {
            let r = at[*cull.at.get(&id)?].rect;
            let (a, b) = (view.to_world([r[0] as f64, r[1] as f64]), view.to_world([r[2] as f64, r[3] as f64]));
            Some([a[0], a[1], b[0], b[1]])
        };
        self.ink.frame(snap, view, theme, ui.sketch, &member_at, &mut items);
        // 连线压在节点下面：节点画完才知道每个节点占多大，所以连线后算、插在节点前面。
        // 连线预算：先收集看得见的，排好序只画前 budget 条，其余聚合（budget.rs）。
        let near: HashSet<Id> = ui.selected.iter().chain(hovered.iter()).filter_map(|id| cull.at.get(id)).map(|&i| cull.base[i].node).collect();
        let confirmed = |id: &Id| snap.nodes.get(id).is_some_and(|n| n.status == Status::Confirmed);
        let mut shown = Vec::new();
        let mut candidates = Vec::new();
        // 两头在哪一帧一帧变，连线本身（谁连谁、样式）随裁剪缓存一起建（cull.rs）。
        for e in &cull.edges {
            let (rel, a, b) = (&snap.relations[e.rel], &at[e.a], &at[e.b]);
            let bbox = [a.at[0].min(b.at[0]), a.at[1].min(b.at[1]), a.at[0].max(b.at[0]), a.at[1].max(b.at[1])];
            if overlaps(bbox, screen) {
                candidates.push(Candidate {
                    a: a.at,
                    b: b.at,
                    near: near.contains(&rel.from) || near.contains(&rel.to),
                    suggested: rel.status == RelationStatus::Suggested,
                    confirmed: confirmed(&rel.from) && confirmed(&rel.to),
                    weight: e.style.weight,
                });
                shown.push((rel, a, b, e.style));
            }
        }
        let picked = budget::pick(&candidates, theme.edge.budget as usize, theme.edge.bundle.cell * dpr);
        let mut lines = Vec::new();
        // 连线上的小字（条数）用主题的批注字体，没写就用全局字体。
        let note_font = if theme.edge.note_font.is_empty() { &theme.global.font } else { &theme.edge.note_font };
        for (a, b, n) in &picked.bundles {
            edge::bundle(&mut lines, *a, *b, *n, &theme.edge.bundle, note_font, dpr);
        }
        let mut suggestions = Vec::new();
        // 折线的圆角和拐弯处的距离是世界单位，跟着缩放。
        let (corner, stub) = (theme.edge.corner * zoom * dpr, theme.edge.stub * zoom * dpr);
        let (curve, open) = (theme.edge.curve, theme.edge.arrow_open);
        for i in picked.keep {
            let (rel, a, b, style) = &shown[i];
            let seed = rel.from.seed() ^ rel.to.seed().rotate_left(17);
            // 树形结构（包含、空间父子）仍走折线，其余稀疏的关系是手画弧线。
            let curve = if rel.kind.is_structure() { 0.0 } else { curve };
            let path = edge::paint(&mut lines, a, b, style, &theme.pencil, zoom, dpr, seed, level == Lod::Dot, Route { corner, stub, curve, open });
            if let (Some(path), RelationStatus::Suggested, RelationKind::Semantic(ty)) = (path, rel.status, &rel.kind) {
                suggestions.push(Suggestion { from: rel.from, to: rel.to, ty: ty.clone(), path });
            }
        }
        self.suggestions = edge_hit::Lines { lines: suggestions, tolerance: theme.edge.hover * dpr };
        // 地名：背景字压在连线和节点下面，其余压在节点上面、悬停的节点下面。
        let tint = |r: Id| basis.patches.get(&r).and_then(Option::as_ref).and_then(|p| p.tint.as_deref());
        // 聚焦时地名都淡出（没有可标的团），画面只剩这一圈。
        let empty = HashMap::new();
        let none = Ends { owner: &empty, at: &[] };
        let input = map::Input { tree: &basis.tree, upper, ends: if focus.is_some() { &none } else { &ends }, solid: &solid, screen, dpr, tint: &tint, titled: level != Lod::Dot };
        let mut back = Vec::new();
        let labels_animating = self.labels.frame(&input, theme, now, &mut back, &mut items);
        back.append(&mut lines);
        items.splice(paper_len..paper_len, back);
        items.append(&mut top);
        // 悬停的节点在命中顺序里也排最后。
        if let Some(i) = rects.iter().position(|(k, _)| Some(*k) == hovered) {
            let r = rects.remove(i);
            rects.push(r);
        }
        self.index = hit::Index::new(&rects);
        if let Some(m) = ui.marquee {
            // 框选的框和套索同一种线（[stroke.lasso]）：卡片是纸、选中不再靠描边，框选的框不能借卡片的样子。
            let sel = &theme.stroke.lasso;
            Pen { pencil: &theme.pencil, color: sel.color.0, width: sel.width * dpr, dpr, seed: 0 }.border(&mut items, m, 0.0, dpr, true);
        }
        Frame { list: DrawList { background: theme.global.background.0, items }, edit, animating: self.motion.sweep() | self.shift.sweep() | labels_animating | waiting }
    }
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1]
}
