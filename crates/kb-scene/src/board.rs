//! 白板这一帧：快照 + 视口 + 主题 → 绘制清单。
//! 每个节点每帧算出"目标样式"（级别、类型、区域、悬停……合并出来的），交给 kb-motion 过渡；
//! 级别切换、悬停、换主题都只是目标变了，没有各自的动画代码（plan.md 5.7）。

use std::collections::HashMap;

use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
use kb_theme::{Lod, NodePatch, NodeStyle, Theme};

use crate::{
    draw::{DrawList, Rect},
    edge, hit, lod,
    node::NodeView,
    shape,
    viewport::Viewport,
};

pub struct Board {
    lod: Lod,
    hovered: Option<u64>,
    motion: Motion<NodeStyle>,
    /// 上一帧每个实例画在哪（命中检测用），按绘制顺序。
    rects: Vec<(u64, Rect)>,
    /// 区域、实例的样式覆盖解析结果，按（主题版本、快照版本）缓存：哪个变了都要重建。
    patches: HashMap<Id, Option<NodePatch>>,
    patches_key: Option<(u64, u64)>,
}

pub struct Frame {
    pub list: DrawList,
    /// 还有过渡在跑：调用方继续请求重绘；否则静止不刷新。
    pub animating: bool,
}

impl Board {
    pub fn new(theme: &Theme, zoom: f64) -> Self {
        Self {
            lod: lod::level(zoom, &theme.lod, Lod::Dot),
            hovered: None,
            motion: Motion::default(),
            rects: Vec::new(),
            patches: HashMap::new(),
            patches_key: None,
        }
    }

    pub fn lod(&self) -> Lod {
        self.lod
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.motion.reduced = on;
    }

    /// cursor：鼠标的屏幕位置（不在白板上时为 None）。now：秒。
    pub fn frame(&mut self, snap: &Snapshot, view: &Viewport, theme: &Theme, cursor: Option<[f32; 2]>, now: f64) -> Frame {
        let level = lod::level(view.zoom, &theme.lod, self.lod);
        let lod_changed = level != self.lod;
        self.lod = level;
        let hovered = cursor.and_then(|p| hit::top(&self.rects, p));
        let hover_changed = [self.hovered, hovered];
        self.hovered = hovered;
        let key = Some((theme.version, snap.rev));
        if self.patches_key != key {
            self.patches = parse_patches(snap, theme);
            self.patches_key = key;
        }

        let (zoom, dpr) = (view.zoom as f32, view.dpr as f32);
        let screen = [0.0, 0.0, view.size[0] as f32, view.size[1] as f32];
        let center = |pos: [f64; 2]| view.to_screen(pos).map(|v| v as f32);
        let mut items = Vec::new();

        // 连线在最下面。节点 id → 第一个实例的中心。
        let mut at: HashMap<Id, [f32; 2]> = HashMap::with_capacity(snap.instances.len());
        for inst in &snap.instances {
            at.entry(inst.node).or_insert_with(|| center(inst.pos));
        }
        for rel in &snap.relations {
            let (Some(&a), Some(&b), Some(style)) = (at.get(&rel.from), at.get(&rel.to), theme.edge.get(rel.kind.theme_key())) else {
                continue;
            };
            let bbox = [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])];
            if overlaps(bbox, screen) {
                edge::paint(&mut items, a, b, style, &theme.pencil, zoom, dpr, rel.from.seed() ^ rel.to.seed().rotate_left(17));
            }
        }

        // 节点。悬停的那个最后画，压在别人上面。
        let mut rects = Vec::with_capacity(snap.instances.len());
        let mut top = Vec::new();
        for inst in &snap.instances {
            let Some(node) = snap.nodes.get(&inst.node) else { continue };
            let key = inst.id.seed();
            let region = self.patches.get(&inst.region).and_then(Option::as_ref);
            let own = self.patches.get(&inst.id).and_then(Option::as_ref);
            let states: &[&str] = if hovered == Some(key) { &["hover"] } else { &[] };
            let look = theme.look(level, &node.kind, region, own, states);
            let mut target = look.style;
            target.radius = shape::radius(look.skin.shape, target.radius, target.size);
            let cause = if lod_changed {
                "lod"
            } else if hover_changed.contains(&Some(key)) {
                "hover"
            } else {
                "default"
            };
            let style = self.motion.drive(key, target, theme.transition(cause), now);
            let view = NodeView {
                style: &style,
                skin: look.skin,
                center: center(inst.pos),
                zoom,
                dpr,
                title: &node.title,
                body: &node.body,
                tag: theme.kind_name(&node.kind),
                font: &theme.global.font,
                pencil: &theme.pencil,
                seed: key,
            };
            let rect = view.rect();
            if overlaps(rect, screen) {
                view.paint(if hovered == Some(key) { &mut top } else { &mut items });
                rects.push((key, rect));
            }
        }
        items.append(&mut top);
        // 悬停的节点在命中顺序里也排最后。
        if let Some(i) = rects.iter().position(|(k, _)| Some(*k) == hovered) {
            let r = rects.remove(i);
            rects.push(r);
        }
        self.rects = rects;
        Frame { list: DrawList { background: theme.global.background.0, items }, animating: self.motion.sweep() }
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
