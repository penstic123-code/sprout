//! 白板这一帧：快照 + 视口 + 主题 → 绘制清单。
//! 每个节点每帧算出"目标样式"（级别、类型、区域、悬停……合并出来的），交给 kb-motion 过渡；
//! 级别切换、悬停、换主题都只是目标变了，没有各自的动画代码（design/visual.md）。

use std::collections::{HashMap, HashSet};

use kb_domain::{Id, RelationKind, RelationStatus, Snapshot, Status};
use kb_motion::Motion;
use kb_theme::{Lod, NodePatch, NodeStyle, Theme, TreeRole};

use crate::{
    budget::{self, Candidate},
    content::Content,
    draw::{DrawList, Point, Rect},
    edge::{self, End},
    edge_hit::{self, Suggestion},
    components::{self, BuildCx},
    hit, ink, lod,
    map::{self, Labels},
    node::NodeView,
    paper,
    pencil::Pen,
    tree::{Role, Tree},
    ui::{EditBox, Ui},
    viewport::Viewport,
};

pub struct Board {
    lod: Lod,
    /// 地图上哪一层是"上层"（design/visual.md「按层级显示和地图文字」）。
    upper: usize,
    labels: Labels,
    /// 层级和要标地名的团，和覆盖一起按同一个键缓存。
    tree: Tree,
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
    /// 区域、实例的样式覆盖解析结果，按（主题版本、快照版本）缓存：哪个变了都要重建。
    patches: HashMap<Id, Option<NodePatch>>,
    /// 每个节点的内容槽（从标题、正文、包含关系认出来），和覆盖一起按同一个键缓存。
    contents: HashMap<Id, Content>,
    /// 树的配色（主题 [tree]）：每个在树里的节点一层覆盖，和覆盖一起按同一个键缓存。
    colors: HashMap<Id, TreeRole>,
    patches_key: Option<(u64, u64)>,
    /// 上一帧聚焦的是哪一圈（成员的指纹）：变了的这一帧样式按 [motion] focus 过渡。
    focus_key: Option<u64>,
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
            tree: Tree::default(),
            hovered: None,
            motion: Motion::default(),
            shift: Motion::default(),
            index: hit::Index::default(),
            suggestions: edge_hit::Lines::default(),
            pills: Vec::new(),
            ink: ink::Layer::default(),
            patches: HashMap::new(),
            contents: HashMap::new(),
            colors: HashMap::new(),
            patches_key: None,
            focus_key: None,
        }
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
    pub fn frame(&mut self, snap: &Snapshot, view: &Viewport, theme: &Theme, ui: &Ui, now: f64) -> Frame {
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
        let key = Some((theme.version, snap.rev));
        if self.patches_key != key {
            self.patches = parse_patches(snap, theme);
            self.contents = contents(snap);
            self.tree = Tree::new(snap);
            self.colors = colors(&self.tree, theme);
            self.patches_key = key;
        }

        let (zoom, dpr) = (view.zoom as f32, view.dpr as f32);
        let screen = [0.0, 0.0, view.size[0] as f32, view.size[1] as f32];
        // 被拖动的实例按预览位置画，连线跟着走。聚焦时一圈实例移到临时位置（偏移走 kb-motion），其余淡出。
        let focus = ui.focus.map(|f| &f.at);
        let shift_spec = theme.transition("focus");
        let shift = &mut self.shift;
        let mut pos_of = |inst: &kb_domain::Instance| {
            let d = match ui.drag {
                Some((ids, d)) if ids.contains(&inst.id) => d,
                _ => [0.0, 0.0],
            };
            let target = focus.and_then(|f| f.get(&inst.id)).map_or([0.0, 0.0], |p| [(p[0] - inst.pos[0]) as f32, (p[1] - inst.pos[1]) as f32]);
            let s = shift.drive(inst.id.seed(), target, shift_spec, now);
            view.to_screen([inst.pos[0] + d[0] + s[0] as f64, inst.pos[1] + d[1] + s[1] as f64]).map(|v| v as f32)
        };
        let mut items = Vec::new();
        let origin = view.to_screen([0.0, 0.0]).map(|v| v as f32);
        paper::paint(&mut items, &theme.global.texture, screen, origin, zoom, dpr);
        let paper_len = items.len();
        // 每个节点第一个实例的中心和矩形，连线两头收到它边上。
        let mut ends: HashMap<Id, End> = HashMap::with_capacity(snap.instances.len());

        // 节点。悬停的那个最后画，压在别人上面。
        let mut rects = Vec::with_capacity(snap.instances.len());
        let mut solid = Vec::new();
        let mut top = Vec::new();
        let mut faint = HashSet::new();
        let mut edit = None;
        for inst in &snap.instances {
            let Some(node) = snap.nodes.get(&inst.node) else { continue };
            let key = inst.id.seed();
            let hover = hovered == Some(inst.id);
            let selected = ui.selected.contains(&inst.id);
            let region = self.patches.get(&inst.region).and_then(Option::as_ref);
            let own = self.patches.get(&inst.id).and_then(Option::as_ref);
            let faded = focus.is_some_and(|f| !f.contains_key(&inst.id));
            // 聚焦时这一圈都带文字，不按地图层级缩成淡点。
            let deep = !map::visible(&self.tree, node.id, upper, levels, focus.is_some());
            let states: Vec<&str> =
                [(hover, "hover"), (selected, "selected"), (deep, "deep"), (faded, "faded")].into_iter().filter(|(on, _)| *on).map(|(_, s)| s).collect();
            let base: Vec<&NodePatch> = region.into_iter().chain(self.colors.get(&node.id).map(|r| r.get(level))).collect();
            let look = theme.look(level, &node.kind, &base, own, Some(node.status.word()), &states);
            let target = look.style;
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
            let style = self.motion.drive(key, target, theme.transition(cause), now);
            let view = NodeView {
                style: &style,
                skin: look.skin,
                center: pos_of(inst),
                zoom,
                dpr,
                content: &self.contents[&node.id],
                kind_name: theme.kind_name(&node.kind),
                font: &theme.global.font,
                font_mono: &theme.global.font_mono,
                pencil: &theme.pencil,
                misregister: theme.global.misregister,
                seed: key,
                editing: ui.editing == Some(inst.id),
            };
            let rect = view.rect();
            // 淡出的卡不连线、不能点；聚焦中这一圈的实例盖过同一节点的别的实例。
            let end = End { at: view.center, rect, opacity: style.opacity };
            if focus.is_some() {
                if !faded {
                    ends.insert(inst.node, end);
                }
            } else {
                ends.entry(inst.node).or_insert(end);
            }
            if deep {
                faint.insert(node.id);
            }
            if overlaps(rect, screen) {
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
        // 笔迹压在卡片上面；跟着卡的笔迹按成员现在的矩形（含拖动预览）重建。看不见的卡只知道中心，当成一个点。
        let at = |id: Id| {
            if let Some((_, r)) = rects.iter().find(|(i, _)| *i == id) {
                let (a, b) = (view.to_world([r[0] as f64, r[1] as f64]), view.to_world([r[2] as f64, r[3] as f64]));
                return Some([a[0], a[1], b[0], b[1]]);
            }
            let inst = snap.instances.iter().find(|i| i.id == id)?;
            let d = match ui.drag {
                Some((ids, d)) if ids.contains(&id) => d,
                _ => [0.0, 0.0],
            };
            let c = [inst.pos[0] + d[0], inst.pos[1] + d[1]];
            Some([c[0], c[1], c[0], c[1]])
        };
        self.ink.frame(snap, view, theme, ui.sketch, &at, &mut items);
        // 连线压在节点下面：节点画完才知道每个节点占多大，所以连线后算、插在节点前面。
        // 连线预算：先收集看得见的，排好序只画前 budget 条，其余聚合（budget.rs）。
        let near: HashSet<Id> = snap.instances.iter().filter(|i| ui.selected.contains(&i.id) || hovered == Some(i.id)).map(|i| i.node).collect();
        let confirmed = |id: &Id| snap.nodes.get(id).is_some_and(|n| n.status == Status::Confirmed);
        let mut shown = Vec::new();
        let mut candidates = Vec::new();
        // 被拒绝的关系只是记忆，不画。
        for rel in snap.relations.iter().filter(|r| r.live()) {
            let sub = match &rel.kind {
                RelationKind::Semantic(t) => Some(t.as_str()),
                _ => None,
            };
            // 压成淡点的节点不连线：地图缩小时只剩上面几层的线，不出聚合粗线。
            if faint.contains(&rel.from) || faint.contains(&rel.to) {
                continue;
            }
            let (Some(a), Some(b), Some(style)) = (ends.get(&rel.from), ends.get(&rel.to), theme.edge.styled(rel.kind.theme_key(), sub, rel.status.word())) else {
                continue;
            };
            let bbox = [a.at[0].min(b.at[0]), a.at[1].min(b.at[1]), a.at[0].max(b.at[0]), a.at[1].max(b.at[1])];
            if overlaps(bbox, screen) {
                candidates.push(Candidate {
                    a: a.at,
                    b: b.at,
                    near: near.contains(&rel.from) || near.contains(&rel.to),
                    suggested: rel.status == RelationStatus::Suggested,
                    confirmed: confirmed(&rel.from) && confirmed(&rel.to),
                    weight: style.weight,
                });
                shown.push((rel, a, b, style));
            }
        }
        let picked = budget::pick(&candidates, theme.edge.budget as usize, theme.edge.bundle.cell * dpr);
        let mut lines = Vec::new();
        for (a, b, n) in &picked.bundles {
            edge::bundle(&mut lines, *a, *b, *n, &theme.edge.bundle, &theme.global.font, dpr);
        }
        let mut suggestions = Vec::new();
        // 折线的圆角和拐弯处的距离是世界单位，跟着缩放。
        let (corner, stub) = (theme.edge.corner * zoom * dpr, theme.edge.stub * zoom * dpr);
        for i in picked.keep {
            let (rel, a, b, style) = &shown[i];
            let seed = rel.from.seed() ^ rel.to.seed().rotate_left(17);
            let path = edge::paint(&mut lines, a, b, style, &theme.pencil, zoom, dpr, seed, level == Lod::Dot, corner, stub);
            if let (Some(path), RelationStatus::Suggested, RelationKind::Semantic(ty)) = (path, rel.status, &rel.kind) {
                suggestions.push(Suggestion { from: rel.from, to: rel.to, ty: ty.clone(), path });
            }
        }
        self.suggestions = edge_hit::Lines { lines: suggestions, tolerance: theme.edge.hover * dpr };
        // 地名：背景字压在连线和节点下面，其余压在节点上面、悬停的节点下面。
        let tint = |r: Id| self.patches.get(&r).and_then(Option::as_ref).and_then(|p| p.tint.as_deref());
        // 聚焦时地名都淡出（没有可标的团），画面只剩这一圈。
        let none = HashMap::new();
        let input = map::Input { tree: &self.tree, upper, ends: if focus.is_some() { &none } else { &ends }, solid: &solid, screen, dpr, tint: &tint, titled: level != Lod::Dot };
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
            // 框选的框用"选中"状态的描边。
            let sel = theme.look(level, "note", &[], None, None, &["selected"]).style.stroke;
            Pen { pencil: &theme.pencil, color: sel.color.0, width: sel.width * dpr, dpr, seed: 0 }.border(&mut items, m, 0.0, dpr, true);
        }
        Frame { list: DrawList { background: theme.global.background.0, items }, edit, animating: self.motion.sweep() | self.shift.sweep() | labels_animating }
    }
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1]
}

/// 区域和实例的覆盖文本解析一次。写错的覆盖当作没有（主题文件本身的错误在加载时就拦下了）。
fn parse_patches(snap: &Snapshot, theme: &Theme) -> HashMap<Id, Option<NodePatch>> {
    let regions = snap.regions.values().map(|r| (r.id, r.style.as_deref()));
    let instances = snap.instances.iter().map(|i| (i.id, i.style.as_deref()));
    regions.chain(instances).filter_map(|(id, text)| Some((id, theme.parse_patch(text?).ok()))).collect()
}

/// 树的配色：分支按序号轮换主题 [tree] tints 里的色板，后代跟它的分支；中心主题不换色板（用区域的）。
fn colors(tree: &Tree, theme: &Theme) -> HashMap<Id, TreeRole> {
    let rule = &theme.tree;
    let tint = |k: usize| (!rule.tints.is_empty()).then(|| rule.tints[k % rule.tints.len()].clone());
    let tinted = |r: &TreeRole, k: usize| {
        let one = |p: &NodePatch| NodePatch { tint: tint(k), ..p.clone() };
        TreeRole { dot: one(&r.dot), label: one(&r.label), card: one(&r.card) }
    };
    let patch = |role: &Role| match *role {
        Role::Root => rule.root.clone(),
        Role::Branch(k) => tinted(&rule.branch, k),
        Role::Leaf(k) => tinted(&rule.leaf, k),
    };
    tree.role.iter().map(|(id, role)| (*id, patch(role))).collect()
}

/// 每个节点的内容槽。数量 = 它包含的子节点数。
fn contents(snap: &Snapshot) -> HashMap<Id, Content> {
    let mut children: HashMap<Id, usize> = HashMap::new();
    for r in snap.relations.iter().filter(|r| r.kind == RelationKind::Contains) {
        *children.entry(r.from).or_default() += 1;
    }
    snap.nodes.values().map(|n| (n.id, Content::parse(&n.title, &n.body, children.get(&n.id).copied().unwrap_or(0)))).collect()
}
