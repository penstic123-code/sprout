//! 白板这一帧：快照 + 视口 + 主题 → 绘制清单。
//! 每个节点每帧算出"目标样式"（级别、类型、区域、悬停……合并出来的），交给 kb-motion 过渡；
//! 级别切换、悬停、换主题都只是目标变了，没有各自的动画代码（design/visual.md）。

use std::collections::{HashMap, HashSet};

use kb_domain::{Id, Instance, Node, RelationKind, RelationStatus, Snapshot, Status};
use kb_motion::Motion;
use kb_theme::{Lod, NodePatch, NodeStyle, Skin, Theme, TreeRole};

use crate::{
    budget::{self, Candidate},
    content::Content,
    cull::{Cull, Ends},
    draw::{DrawList, Point, Rect},
    edge::{self, End},
    edge_hit::{self, Suggestion},
    components::{self, BuildCx},
    hit, ink, lod,
    map::{self, Labels},
    node::{self, NodeView},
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
    colors: Colors,
    patches_key: Option<(u64, u64)>,
    /// 视口裁剪的缓存（cull.rs）。
    cull: Cull,
    /// 上一帧节点的最大半径（屏幕像素）：换级别过渡中裁剪框按两级里大的放。
    reach: f32,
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
            colors: Colors::default(),
            patches_key: None,
            focus_key: None,
            cull: Cull::default(),
            reach: 0.0,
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
        let mut items = Vec::new();
        let origin = view.to_screen([0.0, 0.0]).map(|v| v as f32);
        paper::paint(&mut items, &theme.global.texture, screen, origin, zoom, dpr);
        let paper_len = items.len();
        let focusing = focus.is_some();
        let deep_of = |node: Id| !map::visible(&self.tree, node, upper, levels, focusing);
        // 目标样式按（类型、区域覆盖、实例覆盖、状态、四种界面状态）在这一帧里缓存：级别和主题在一帧里不变，
        // 一万个实例只有几十种组合，合并只做几十次（review/2026-11-24-p1p2.md 条 29）。
        let mut looks = Looks::new();
        let cull_key = (theme.version, snap.rev, level, upper, focus_key);
        if !self.cull.fresh(cull_key) {
            let (patches, colors) = (&self.patches, &self.colors);
            let entries = snap.instances.iter().enumerate().filter_map(|(i, inst)| {
                let node = snap.nodes.get(&inst.node)?;
                let faded = focus.is_some_and(|f| !f.contains_key(&inst.id));
                let (style, _, k) = look(&mut looks, theme, level, patches, colors, inst, node, [false, false, deep_of(node.id), faded]);
                Some((i, inst.pos, inst.id, node.id, k, style, faded))
            });
            self.cull.rebuild(cull_key, entries, focusing);
            self.cull.rebuild_edges(snap, theme, deep_of);
        }
        // 每个实例的中心和矩形（连线两头收到它边上，地名按它定位）：先按缓存的目标样式算，走完整路径的下面再盖掉。
        let styles = &self.cull.styles;
        let mut at: Vec<End> = self
            .cull
            .base
            .iter()
            .map(|b| {
                let s = &styles[b.look as usize];
                let center = view.to_screen(snap.instances[b.inst].pos).map(|v| v as f32);
                End { at: center, rect: node::rect(s, center, zoom, dpr), opacity: s.opacity }
            })
            .collect();
        // 走完整路径的实例：屏幕附近的（R 树按世界坐标查，框往外放一个节点的最大半径），加上选中、拖动、悬停的
        // （样式、位置和缓存的不同）。聚焦进出时一圈实例在移动，全部都走。按快照顺序画，叠放次序不变。
        let picked: Vec<usize> = if shifting {
            (0..self.cull.base.len()).collect()
        } else {
            let reach = styles.iter().map(|s| node::reach(s, zoom, dpr)).fold(0.0, f32::max);
            // 换级别时样式还在从上一级过渡，按两级里大的放。
            let pad = (reach.max(self.reach) / dpr / zoom) as f64;
            self.reach = reach;
            let (lo, hi) = (view.to_world([0.0, 0.0]), view.to_world(view.size));
            let dragged = ui.drag.map(|(ids, _)| ids);
            let special = ui.selected.iter().chain(dragged.into_iter().flatten()).chain(hovered.iter());
            let mut v: Vec<usize> = self.cull.within([lo[0] - pad, lo[1] - pad], [hi[0] + pad, hi[1] + pad]).collect();
            v.extend(special.filter_map(|id| self.cull.at.get(id).copied()));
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
            let b = &self.cull.base[i];
            let inst = &snap.instances[b.inst];
            let node = &snap.nodes[&b.node];
            let key = inst.id.seed();
            let hover = hovered == Some(inst.id);
            let faded = focus.is_some_and(|f| !f.contains_key(&inst.id));
            // 聚焦时这一圈都带文字，不按地图层级缩成淡点。
            let deep = deep_of(node.id);
            let (target, skin, _) = look(&mut looks, theme, level, &self.patches, &self.colors, inst, node, [hover, ui.selected.contains(&inst.id), deep, faded]);
            let mut view = NodeView {
                style: &target,
                skin,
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
        let ends = Ends { owner: &self.cull.owner, at: &at };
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
        // 笔迹压在卡片上面；语义笔迹按成员现在的位置（含拖动预览）重建。
        let member_at = |id: Id| {
            let inst = &snap.instances[self.cull.base[*self.cull.at.get(&id)?].inst];
            let d = match ui.drag {
                Some((ids, d)) if ids.contains(&id) => d,
                _ => [0.0, 0.0],
            };
            Some([inst.pos[0] + d[0], inst.pos[1] + d[1]])
        };
        self.ink.frame(snap, view, theme, ui.sketch, &member_at, &mut items);
        // 连线压在节点下面：节点画完才知道每个节点占多大，所以连线后算、插在节点前面。
        // 连线预算：先收集看得见的，排好序只画前 budget 条，其余聚合（budget.rs）。
        let near: HashSet<Id> = ui.selected.iter().chain(hovered.iter()).filter_map(|id| self.cull.at.get(id)).map(|&i| self.cull.base[i].node).collect();
        let confirmed = |id: &Id| snap.nodes.get(id).is_some_and(|n| n.status == Status::Confirmed);
        let mut shown = Vec::new();
        let mut candidates = Vec::new();
        // 两头在哪一帧一帧变，连线本身（谁连谁、样式）随裁剪缓存一起建（cull.rs）。
        for e in &self.cull.edges {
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
        let empty = HashMap::new();
        let none = Ends { owner: &empty, at: &[] };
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

/// 一帧里的样式缓存，键：（类型、有覆盖的区域、树配色的号、有覆盖的实例、状态、四种界面状态的位）；值带一个按出现先后编的号。
type Looks<'t> = HashMap<(&'t str, Option<Id>, Option<u32>, Option<Id>, &'static str, u8), (NodeStyle, &'t Skin, u32)>;

/// 实例这一帧的目标样式、皮肤和样式的号（同号同样式，裁剪缓存按号去重，不用逐个比样式）。
/// flags：悬停、选中、淡点、淡出（顺序同 STATES）。
#[allow(clippy::too_many_arguments)]
fn look<'t>(
    looks: &mut Looks<'t>,
    theme: &'t Theme,
    level: Lod,
    patches: &'t HashMap<Id, Option<NodePatch>>,
    colors: &'t Colors,
    inst: &Instance,
    node: &'t Node,
    flags: [bool; 4],
) -> (NodeStyle, &'t Skin, u32) {
    let region = patches.get(&inst.region).and_then(Option::as_ref);
    let color = colors.of.get(&node.id).copied();
    let own = patches.get(&inst.id).and_then(Option::as_ref);
    let bits = flags.iter().enumerate().fold(0u8, |b, (i, on)| b | (u8::from(*on) << i));
    let status = node.status.word();
    let next = looks.len() as u32;
    *looks.entry((node.kind.as_str(), region.map(|_| inst.region), color, own.map(|_| inst.id), status, bits)).or_insert_with(|| {
        let states: Vec<&str> = STATES.iter().zip(flags).filter(|(_, on)| *on).map(|(s, _)| *s).collect();
        // 区域在下，树配色盖在上面（中心主题没有色板，用区域的）。
        let base: Vec<&NodePatch> = region.into_iter().chain(color.map(|c| colors.roles[c as usize].get(level))).collect();
        let look = theme.look(level, &node.kind, &base, own, Some(status), &states);
        (look.style, look.skin, next)
    })
}

/// 四种界面状态，顺序和样式缓存键里的位一致。
const STATES: [&str; 4] = ["hover", "selected", "deep", "faded"];

fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1]
}

/// 区域和实例的覆盖文本解析一次。写错的覆盖当作没有（主题文件本身的错误在加载时就拦下了）。
fn parse_patches(snap: &Snapshot, theme: &Theme) -> HashMap<Id, Option<NodePatch>> {
    let regions = snap.regions.values().map(|r| (r.id, r.style.as_deref()));
    let instances = snap.instances.iter().map(|i| (i.id, i.style.as_deref()));
    regions.chain(instances).filter_map(|(id, text)| Some((id, theme.parse_patch(text?).ok()))).collect()
}

/// 树的配色：每种（位置、色板）一份覆盖，节点只记它的号——样式缓存按号做键，一万个节点仍只合并几十次。
#[derive(Default)]
struct Colors {
    roles: Vec<TreeRole>,
    of: HashMap<Id, u32>,
}

/// 分支按序号轮换主题 [tree] tints 里的色板，后代跟它的分支；中心主题不换色板（用区域的）。
/// 号：0 是中心，1 + 2k 是第 k 种色板的分支，2 + 2k 是它的后代。
fn colors(tree: &Tree, theme: &Theme) -> Colors {
    let rule = &theme.tree;
    let n = rule.tints.len().max(1);
    let tinted = |r: &TreeRole, k: usize| {
        let one = |p: &NodePatch| NodePatch { tint: rule.tints.get(k).cloned(), ..p.clone() };
        TreeRole { dot: one(&r.dot), label: one(&r.label), card: one(&r.card) }
    };
    let roles = std::iter::once(rule.root.clone()).chain((0..n).flat_map(|k| [tinted(&rule.branch, k), tinted(&rule.leaf, k)])).collect();
    let slot = |role: &Role| match *role {
        Role::Root => 0,
        Role::Branch(k) => 1 + 2 * (k % n) as u32,
        Role::Leaf(k) => 2 + 2 * (k % n) as u32,
    };
    Colors { roles, of: tree.role.iter().map(|(id, role)| (*id, slot(role))).collect() }
}

/// 每个节点的内容槽。数量 = 它包含的子节点数。
fn contents(snap: &Snapshot) -> HashMap<Id, Content> {
    let mut children: HashMap<Id, usize> = HashMap::new();
    for r in snap.relations.iter().filter(|r| r.kind == RelationKind::Contains) {
        *children.entry(r.from).or_default() += 1;
    }
    snap.nodes.values().map(|n| (n.id, Content::parse(&n.title, &n.body, children.get(&n.id).copied().unwrap_or(0)))).collect()
}
