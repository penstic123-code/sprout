//! 空间几何（design/space-build.md「框的几何」）：从里往外算每个框的外框，和"子 → 父"的坐标变换。
//! 纯函数：输入只有实例的位置、尺寸和设置里的槽，不看主题。kb-command 放卡、kb-scene 画框、kb-app 换坐标调的是同一份，
//! 所以"框多大"、"框里的点在外面哪"、"往上有哪几层"各只有一种答案。框的外框每次现算、不存。

use std::collections::HashMap;

use kb_domain::{Id, Instance, Snapshot};

use crate::{
    place::Rect,
    room::{Container, Level},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    /// 一张卡占的格子；没写尺寸的卡按它算，框不小于它。
    pub slot: [f64; 2],
    /// 框里内容缩小的比例（子 → 父）。
    pub scale: f64,
    /// 内容外接框到框边的空隙（父级坐标）。
    pub pad: f64,
    /// 留白的另外几档：实例 `pad` 是这里的下标，空隙 = pad × 这一档的倍数；没写档（或档已不在）就是标准 pad。
    /// 定长两档（紧、松）：Geometry 要能复制、当缓存键，调色盘也正好是"标准 + 两档"三格。
    pub pads: [f64; 2],
    /// 框顶上留给名字的版面：高 = 框身（下面 `Frame::body`）短边的这么多倍。
    pub title_band: f64,
    /// 名字版面高的上限：一张卡槽高的这么多倍。大框不让名字跟着框一起变大（盖住上面的卡、又大又空）。
    pub title_max: f64,
}

impl Geometry {
    /// 名字版面有多高（父级坐标）：框身短边的 `title_band` 倍，封顶 `title_max` 张卡槽高。
    pub fn band(&self, body: [f64; 2]) -> f64 {
        (self.title_band * body[0].min(body[1])).min(self.title_max * self.slot[1])
    }

    /// 框身 → 整个框：宽不变，顶上加名字版面。
    fn outer(&self, body: [f64; 2]) -> [f64; 2] {
        [body[0], body[1] + self.band(body)]
    }

    /// 整个框 → 框身（`outer` 反过来）：拉手柄改大小拿到的是整个框，实例的 `size` 存框身。
    pub fn body(&self, [w, h]: [f64; 2]) -> [f64; 2] {
        let r = self.title_band;
        let free = [w, if h <= w * (1.0 + r) { h / (1.0 + r) } else { h - r * w }];
        // 按比例算出的版面超过上限时，版面就是上限，框身 = 整个框减上限。
        if self.band(free) < r * free[0].min(free[1]) { [w, h - self.title_max * self.slot[1]] } else { free }
    }

    /// 框的留白（父级坐标）：标准 pad × 实例留白档的倍数；没写档或档已不在就是标准。导出摊开框时用同一条。
    pub fn pad_for(&self, tier: Option<u8>) -> f64 {
        self.pad * tier.and_then(|k| self.pads.get(k as usize)).copied().unwrap_or(1.0)
    }
}

/// 一个实例：`parent` 是空间父级（枢纽卡的实例），`pos` 是它的中心点，在父级的局部坐标里。
#[derive(Clone, Debug)]
pub struct Item {
    pub id: Id,
    pub parent: Option<Id>,
    pub pos: [f64; 2],
    pub size: Option<[f64; 2]>,
    /// 留白档（`Geometry::pads` 的下标），只对框有用。
    pub pad: Option<u8>,
    /// 没有子项时也是框（新建的空子白板、AI 演示板）。
    pub frame: bool,
}

impl Item {
    pub fn of(snap: &Snapshot, i: &Instance) -> Item {
        Item {
            id: i.id,
            parent: i.parent,
            pos: i.pos,
            size: i.size,
            pad: i.pad,
            frame: snap.nodes.get(&i.node).is_some_and(kb_domain::board::is_board),
        }
    }
}

impl From<&Instance> for Item {
    fn from(i: &Instance) -> Item {
        Item { id: i.id, parent: i.parent, pos: i.pos, size: i.size, pad: i.pad, frame: false }
    }
}

/// 有子项（或显式建成的空子白板）的实例才有框。框 = 顶上一条名字版面 + 下面的框身；子项连同留白都在框身里，所以名字压不到内容。
/// `size` 是整个框在父级坐标里的大小，`min_size` 是刚好包住子项时整个框的大小，`origin` 是子项局部坐标里落在整个框中心的那一点。
/// `body` 是框身（含手动拉大，不小于 `min_size` 的框身）：实例的 `size` 存的就是它，版面每次现算、不存。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub size: [f64; 2],
    pub min_size: [f64; 2],
    pub origin: [f64; 2],
    pub body: [f64; 2],
    /// 这块框自己的留白（父级坐标），`room` 判断框身要不要长也用它。
    pub pad: f64,
}

impl Frame {
    /// `origin` 是框身中心落着的局部点；整个框比框身往上多一条版面，所以框中心比它高半条。
    fn of(g: &Geometry, body: [f64; 2], min_body: [f64; 2], origin: [f64; 2], pad: f64) -> Frame {
        let origin = [origin[0], origin[1] - g.band(body) / (2.0 * g.scale)];
        Frame { size: g.outer(body), min_size: g.outer(min_body), origin, body, pad }
    }

    /// 名字版面的高（父级坐标）。
    pub fn band(&self) -> f64 {
        self.size[1] - self.body[1]
    }

    /// 框身中心落着的局部点。
    pub fn body_origin(&self, scale: f64) -> [f64; 2] {
        [self.origin[0], self.origin[1] + self.band() / (2.0 * scale)]
    }
}

pub struct Spaces {
    g: Geometry,
    items: HashMap<Id, (Option<Id>, [f64; 2])>,
    sizes: HashMap<Id, [f64; 2]>,
    frames: HashMap<Id, Frame>,
}

/// 空间嵌套深度的上限：万一数据里有环，往上走在这里停下。
const DEPTH: usize = 64;

/// 框里的局部点 `p` → 父级坐标。`origin` 是框里落在框中心的那一点，`pos` 是框中心在父级里的位置，`scale` 是子 → 父的比例。
/// 全程序只有这一份公式：画框、换坐标系、放卡都从这里换算。
pub fn up(origin: [f64; 2], pos: [f64; 2], scale: f64, p: [f64; 2]) -> [f64; 2] {
    [pos[0] + (p[0] - origin[0]) * scale, pos[1] + (p[1] - origin[1]) * scale]
}

/// 反过来：父级坐标 → 框里的局部点。
pub fn down(origin: [f64; 2], pos: [f64; 2], scale: f64, q: [f64; 2]) -> [f64; 2] {
    [origin[0] + (q[0] - pos[0]) / scale, origin[1] + (q[1] - pos[1]) / scale]
}

/// 从 `from` 起沿 `parent` 一层层往外走（含 `from` 自己），最多 `DEPTH` 步：数据里万一有环也会停。
/// 沿空间父级往上的循环都走这里（按 id 的、按下标的都行），环的保护只写这一处。
pub fn chain<T: Copy>(from: Option<T>, mut parent: impl FnMut(T) -> Option<T>) -> impl Iterator<Item = T> {
    std::iter::successors(from, move |&x| parent(x)).take(DEPTH)
}

/// 快照里的实例 `id` 自己和它往外的一串空间父级（从里往外）。不在快照里的 id 是空的。
pub fn ancestors(snap: &Snapshot, id: Id) -> impl Iterator<Item = &Instance> {
    chain(snap.instance(id), |i| i.parent.and_then(|p| snap.instance(p)))
}

/// 选中的实例里真正被拖 / 被挪的那些：祖先（沿 `parent` 往上）也被选中的不算，它跟着框走。
/// 界面画拖动预览、松手发 `Shift`、命令层 `gather` 都用这一份，否则框里的卡会被拽出框、预览里也位移两次。
pub fn lifted(snap: &Snapshot, ids: &std::collections::HashSet<Id>) -> std::collections::HashSet<Id> {
    let held = |id: &Id| ancestors(snap, *id).skip(1).any(|a| ids.contains(&a.id));
    ids.iter().filter(|id| !held(id)).copied().collect()
}

impl Spaces {
    /// 整个快照的几何：运行时"从快照建"都走这里。只算一棵子树的（命令层判断框长没长大）用 `new`。
    pub fn of(snap: &Snapshot, g: Geometry) -> Spaces {
        Spaces::new(&snap.instances.iter().map(|i| Item::of(snap, i)).collect::<Vec<_>>(), g)
    }

    /// 同 `of`，卡（没有子项、不是子白板的实例）按 `cards` 里量好的尺寸占地方（白板量的卡多高，design/canvas-objects.md「卡多高」）；
    /// 框的大小照旧从子项算，实例写的仍是框身。
    pub fn of_measured(snap: &Snapshot, g: Geometry, cards: &HashMap<Id, [f64; 2]>) -> Spaces {
        let parents: std::collections::HashSet<Id> = snap.instances.iter().filter_map(|i| i.parent).collect();
        let items: Vec<Item> = snap
            .instances
            .iter()
            .map(|i| {
                let mut item = Item::of(snap, i);
                if !item.frame && !parents.contains(&i.id) {
                    item.size = cards.get(&i.id).copied().or(item.size);
                }
                item
            })
            .collect();
        Spaces::new(&items, g)
    }

    pub fn new(items: &[Item], g: Geometry) -> Spaces {
        let by_id: HashMap<Id, &Item> = items.iter().map(|i| (i.id, i)).collect();
        let mut kids: HashMap<Id, Vec<&Item>> = HashMap::new();
        items.iter().filter_map(|i| Some((i.parent?, i))).for_each(|(p, i)| kids.entry(p).or_default().push(i));
        let mut s = Spaces { g, items: items.iter().map(|i| (i.id, (i.parent, i.pos))).collect(), sizes: HashMap::new(), frames: HashMap::new() };
        for i in items {
            measure(i.id, &by_id, &kids, &mut s, &mut Vec::new());
        }
        s
    }

    /// 这个实例在父级坐标里占多大：有框是框，没有是自己的尺寸或一个槽。
    pub fn size(&self, id: Id) -> [f64; 2] {
        self.sizes.get(&id).copied().unwrap_or(self.g.slot)
    }

    /// 算出来的大小（框或有尺寸的卡）；这个 id 不在输入里（同一批新建的实例）就用 `own`，再没有就是一个槽。
    pub fn size_or(&self, id: Id, own: Option<[f64; 2]>) -> [f64; 2] {
        self.sizes.get(&id).copied().or(own).unwrap_or(self.g.slot)
    }

    pub fn frame(&self, id: Id) -> Option<&Frame> {
        self.frames.get(&id)
    }

    /// 从空间 `space`（框的实例，None = 根空间）起往外一层层的空间，给 `room` 用：每层里直接摆着的东西由 `kids` 给（本层局部坐标），
    /// 框的外框和框身在这里按真几何算（版面只在这个文件里认）。
    pub fn levels(&self, space: Option<Id>, kids: impl Fn(Option<Id>) -> Vec<(Id, Rect)>) -> Vec<Level> {
        let mut out = Vec::new();
        let mut cur = space;
        for _ in 0..DEPTH {
            let frame = cur.and_then(|f| self.container(f));
            out.push(Level { sibs: kids(cur), frame });
            match (cur, frame) {
                (Some(f), Some(_)) => cur = self.items.get(&f).and_then(|i| i.0),
                _ => break,
            }
        }
        out
    }

    /// 框 `id` 给 `room` 的几何：整个框在父级里的外框、框身在框里局部坐标中的位置、局部 → 父级的比例。
    fn container(&self, id: Id) -> Option<Container> {
        let f = self.frames.get(&id)?;
        let (_, pos) = self.place(id);
        let scale = self.g.scale;
        Some(Container { id, rect: Rect { c: pos, s: f.size }, body: Rect { c: f.body_origin(scale), s: f.body.map(|v| v / scale) }, scale, pad: f.pad, g: self.g })
    }

    /// 框 `frame` 的 (origin, pos)：里面落在框中心的那一点、框在父级里的中心。
    fn place(&self, frame: Id) -> ([f64; 2], [f64; 2]) {
        (self.frames.get(&frame).map_or([0.0; 2], |f| f.origin), self.items.get(&frame).map_or([0.0; 2], |i| i.1))
    }

    /// 空间 `from` 里的点换算到空间 `to`（None = 根空间）里：先一层层换到根空间，再一层层换进 `to`。
    pub fn convert(&self, from: Option<Id>, to: Option<Id>, p: [f64; 2]) -> [f64; 2] {
        let parent = |f: Id| self.items.get(&f).and_then(|i| i.0);
        let world = chain(from, parent).fold(p, |q, f| {
            let (o, pos) = self.place(f);
            up(o, pos, self.g.scale, q)
        });
        let inward: Vec<Id> = chain(to, parent).collect();
        inward.iter().rev().fold(world, |q, &f| {
            let (o, pos) = self.place(f);
            down(o, pos, self.g.scale, q)
        })
    }
}

/// 看不到主题的地方（命令层、导出）估一张卡占多大：实例写的尺寸；没写用槽；高跟内容（`AUTO_H`）的量不了字，高用槽高。
/// 白板（kb-scene space.rs）把量好的尺寸先填进 `Item`，画、点中用的是量好的那个（design/canvas-objects.md「卡多高」）。
pub fn footprint(size: Option<[f64; 2]>, slot: [f64; 2]) -> [f64; 2] {
    size.map_or(slot, |[w, h]| [w, if h > kb_domain::instance::AUTO_H { h } else { slot[1] }])
}

fn measure(id: Id, by_id: &HashMap<Id, &Item>, kids: &HashMap<Id, Vec<&Item>>, s: &mut Spaces, stack: &mut Vec<Id>) -> [f64; 2] {
    if let Some(&z) = s.sizes.get(&id) {
        return z;
    }
    let me = by_id.get(&id);
    let own = footprint(me.and_then(|i| i.size), s.g.slot);
    let Some(ks) = kids.get(&id).filter(|_| !stack.contains(&id)) else {
        if me.is_some_and(|i| i.frame) {
            let min = s.g.slot;
            let body = me.and_then(|i| i.size).map(|want| [0, 1].map(|a| want[a].max(min[a]))).unwrap_or([s.g.slot[0] * 2.0, s.g.slot[1] * 2.0]);
            let frame = Frame::of(&s.g, body, min, [0.0, 0.0], s.g.pad_for(me.and_then(|i| i.pad)));
            s.frames.insert(id, frame);
            s.sizes.insert(id, frame.size);
            return frame.size;
        }
        s.sizes.insert(id, own);
        return own;
    };
    stack.push(id);
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for k in ks {
        let z = measure(k.id, by_id, kids, s, stack);
        for a in 0..2 {
            lo[a] = lo[a].min(k.pos[a] - z[a] / 2.0);
            hi[a] = hi[a].max(k.pos[a] + z[a] / 2.0);
        }
    }
    stack.pop();
    let pad = s.g.pad_for(me.and_then(|i| i.pad));
    let min = [0, 1].map(|a| ((hi[a] - lo[a]) * s.g.scale + 2.0 * pad).max(s.g.slot[a]));
    let (body, origin) = match me.and_then(|i| i.size) {
        Some(want) => {
            let need_lo = [0, 1].map(|a| lo[a] - pad / s.g.scale);
            let need_hi = [0, 1].map(|a| hi[a] + pad / s.g.scale);
            let half = [0, 1].map(|a| want[a].max(s.g.slot[a]) / (2.0 * s.g.scale));
            let u_lo = [0, 1].map(|a| (-half[a]).min(need_lo[a]));
            let u_hi = [0, 1].map(|a| half[a].max(need_hi[a]));
            (
                [0, 1].map(|a| ((u_hi[a] - u_lo[a]) * s.g.scale).max(s.g.slot[a])),
                [0, 1].map(|a| (u_lo[a] + u_hi[a]) / 2.0),
            )
        }
        None => (min, [0, 1].map(|a| (lo[a] + hi[a]) / 2.0)),
    };
    let frame = Frame::of(&s.g, body, min, origin, pad);
    s.frames.insert(id, frame);
    s.sizes.insert(id, frame.size);
    frame.size
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> Id {
        Id(n as u128)
    }
    const G: Geometry = Geometry { slot: [100.0, 80.0], scale: 0.5, pad: 10.0, pads: [0.5, 2.0], title_band: 0.1, title_max: 10.0 };

    fn item(n: u8, parent: Option<u8>, pos: [f64; 2]) -> Item {
        Item { id: id(n), parent: parent.map(id), pos, size: None, pad: None, frame: false }
    }

    #[test]
    fn frame_wraps_children_and_nests() {
        // 框 1 里两张卡：外接框 300 × 80 → 150 + 20 = 170 宽，框身高 80 × 0.5 + 20 = 60 → 不小于槽 80；顶上再加版面 0.1 × 80。
        let s = Spaces::new(&[item(1, None, [0.0, 0.0]), item(2, Some(1), [-100.0, 0.0]), item(3, Some(1), [100.0, 0.0])], G);
        let f = s.frame(id(1)).unwrap();
        assert_eq!((f.body, f.size), ([170.0, 80.0], [170.0, 88.0]));
        // 整个框换回框身（改大小松手走这条），两种长宽都对得上。
        for body in [[170.0, 80.0], [80.0, 170.0]] {
            let back = G.body(G.outer(body));
            assert!((back[1] - body[1]).abs() < 1e-9);
        }
        // 大框的版面封顶（槽高 80 × 0.25 = 20），整个框 ↔ 框身往返也对得上。
        let capped = Geometry { title_max: 0.25, ..G };
        for body in [[1000.0, 900.0], [900.0, 1000.0], [1000.0, 60.0]] {
            assert!(capped.band(body) <= 20.0);
            let back = capped.body(capped.outer(body));
            assert!((back[0] - body[0]).abs() < 1e-9 && (back[1] - body[1]).abs() < 1e-9, "{body:?} {back:?}");
        }
        assert_eq!(s.size(id(2)), [100.0, 80.0]);
        // 局部点 → 根：内容中心 (0,0) 落在框身中心，比框中心低半条版面；(100,0) 往右 50。
        assert_eq!(s.convert(Some(id(1)), None, [100.0, 0.0]), [50.0, 4.0]);
        // 往返不变。
        let back = s.convert(None, Some(id(1)), [50.0, 4.0]);
        assert!((back[0] - 100.0).abs() < 1e-9);
    }

    #[test]
    fn cycle_does_not_hang() {
        let s = Spaces::new(&[item(1, Some(2), [0.0; 2]), item(2, Some(1), [0.0; 2])], G);
        let _ = s.convert(Some(id(1)), None, [1.0, 1.0]);
    }
}
