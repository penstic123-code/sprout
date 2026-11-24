//! 白板这一帧：快照 + 视口 + 主题 → 绘制清单。
//! 每个节点每帧算出"目标样式"（级别、类型、区域、悬停……合并出来的），交给 kb-motion 过渡；
//! 级别切换、悬停、换主题都只是目标变了，没有各自的动画代码（design/visual.md）。

use std::collections::HashMap;

use kb_domain::{Id, RelationKind, Snapshot};
use kb_motion::Motion;
use kb_theme::{Lod, NodePatch, NodeStyle, Theme};

use crate::{
    content::Content,
    draw::{DrawList, Point, Rect},
    edge::{self, End},
    hit, lod,
    map::{self, Labels},
    node::NodeView,
    paper,
    pencil::Pen,
    tree::Tree,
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
    /// 上一帧每个实例画在哪（命中检测用）。
    index: hit::Index,
    /// 区域、实例的样式覆盖解析结果，按（主题版本、快照版本）缓存：哪个变了都要重建。
    patches: HashMap<Id, Option<NodePatch>>,
    /// 每个节点的内容槽（从标题、正文、包含关系认出来），和覆盖一起按同一个键缓存。
    contents: HashMap<Id, Content>,
    patches_key: Option<(u64, u64)>,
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
            index: hit::Index::default(),
            patches: HashMap::new(),
            contents: HashMap::new(),
            patches_key: None,
        }
    }

    pub fn lod(&self) -> Lod {
        self.lod
    }

    /// 屏幕点下最上面的实例（按上一帧画的位置）。
    pub fn top(&self, p: Point) -> Option<Id> {
        self.index.top(p)
    }

    /// 和屏幕框重叠的实例。
    pub fn within(&self, r: Rect) -> Vec<Id> {
        self.index.within(r)
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.motion.reduced = on;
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
        let key = Some((theme.version, snap.rev));
        if self.patches_key != key {
            self.patches = parse_patches(snap, theme);
            self.contents = contents(snap);
            self.tree = Tree::new(snap);
            self.patches_key = key;
        }

        let (zoom, dpr) = (view.zoom as f32, view.dpr as f32);
        let screen = [0.0, 0.0, view.size[0] as f32, view.size[1] as f32];
        // 被拖动的实例按预览位置画，连线跟着走。
        let pos_of = |inst: &kb_domain::Instance| {
            let d = match ui.drag {
                Some((ids, d)) if ids.contains(&inst.id) => d,
                _ => [0.0, 0.0],
            };
            view.to_screen([inst.pos[0] + d[0], inst.pos[1] + d[1]]).map(|v| v as f32)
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
        let mut edit = None;
        for inst in &snap.instances {
            let Some(node) = snap.nodes.get(&inst.node) else { continue };
            let key = inst.id.seed();
            let hover = hovered == Some(inst.id);
            let selected = ui.selected.contains(&inst.id);
            let region = self.patches.get(&inst.region).and_then(Option::as_ref);
            let own = self.patches.get(&inst.id).and_then(Option::as_ref);
            let deep = self.tree.level.get(&node.id).is_some_and(|l| map::deep(*l, upper, levels));
            let states: Vec<&str> = [(hover, "hover"), (selected, "selected"), (deep, "deep")].into_iter().filter(|(on, _)| *on).map(|(_, s)| s).collect();
            let look = theme.look(level, &node.kind, region, own, &states);
            let target = look.style;
            let cause = if lod_changed {
                "lod"
            } else if upper_changed {
                "map"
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
            ends.entry(inst.node).or_insert(End { at: view.center, rect, opacity: style.opacity });
            if overlaps(rect, screen) {
                if view.editing {
                    edit = Some(view.edit_box());
                }
                view.paint(if hover { &mut top } else { &mut items });
                rects.push((inst.id, rect));
                if !deep {
                    solid.push(rect);
                }
            }
        }
        // 连线压在节点下面：节点画完才知道每个节点占多大，所以连线后算、插在节点前面。
        let mut lines = Vec::new();
        for rel in &snap.relations {
            let (Some(a), Some(b), Some(style)) = (ends.get(&rel.from), ends.get(&rel.to), theme.edge.get(rel.kind.theme_key())) else {
                continue;
            };
            let bbox = [a.at[0].min(b.at[0]), a.at[1].min(b.at[1]), a.at[0].max(b.at[0]), a.at[1].max(b.at[1])];
            if overlaps(bbox, screen) {
                let seed = rel.from.seed() ^ rel.to.seed().rotate_left(17);
                edge::paint(&mut lines, a, b, style, &theme.pencil, zoom, dpr, seed, level == Lod::Dot);
            }
        }
        // 地名：背景字压在连线和节点下面，其余压在节点上面、悬停的节点下面。
        let tint = |r: Id| self.patches.get(&r).and_then(Option::as_ref).and_then(|p| p.tint.as_deref());
        let input = map::Input { tree: &self.tree, upper, ends: &ends, solid: &solid, screen, dpr, tint: &tint };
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
            let sel = theme.look(level, "note", None, None, &["selected"]).style.stroke;
            Pen { pencil: &theme.pencil, color: sel.color.0, width: sel.width * dpr, dpr, seed: 0 }.border(&mut items, m, 0.0, dpr, true);
        }
        Frame { list: DrawList { background: theme.global.background.0, items }, edit, animating: self.motion.sweep() | labels_animating }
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

/// 每个节点的内容槽。数量 = 它包含的子节点数。
fn contents(snap: &Snapshot) -> HashMap<Id, Content> {
    let mut children: HashMap<Id, usize> = HashMap::new();
    for r in snap.relations.iter().filter(|r| r.kind == RelationKind::Contains) {
        *children.entry(r.from).or_default() += 1;
    }
    snap.nodes.values().map(|n| (n.id, Content::parse(&n.title, &n.body, children.get(&n.id).copied().unwrap_or(0)))).collect()
}
