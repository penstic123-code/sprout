//! 空间几何（design/space-build.md「框的几何」）：从里往外算每个框的外框，和"子 → 父"的坐标变换。
//! 纯函数：输入只有实例的位置、尺寸和设置里的槽，不看主题。kb-command 放卡、kb-scene 画框、kb-app 进出框调的是同一份，
//! 所以"框多大"、"框里的点在外面哪"、"往上有哪几层"各只有一种答案。框的外框每次现算、不存。

use std::collections::HashMap;

use kb_domain::{Id, Instance, Snapshot};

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
}

impl Geometry {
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

/// 有子项（或显式建成的空子白板）的实例才有框。`size` 是框在父级坐标里的实际大小（含手动拉大，至少 `min_size`），
/// `min_size` 是刚好包住子项的最小尺寸，`origin` 是子项局部坐标里落在框中心的那一点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub size: [f64; 2],
    pub min_size: [f64; 2],
    pub origin: [f64; 2],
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
/// 全程序只有这一份公式：画框、进出框换坐标系、放卡都从这里换算。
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

impl Spaces {
    /// 整个快照的几何：运行时"从快照建"都走这里。只算一棵子树的（命令层判断框长没长大）用 `new`。
    pub fn of(snap: &Snapshot, g: Geometry) -> Spaces {
        Spaces::new(&snap.instances.iter().map(|i| Item::of(snap, i)).collect::<Vec<_>>(), g)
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

fn measure(id: Id, by_id: &HashMap<Id, &Item>, kids: &HashMap<Id, Vec<&Item>>, s: &mut Spaces, stack: &mut Vec<Id>) -> [f64; 2] {
    if let Some(&z) = s.sizes.get(&id) {
        return z;
    }
    let me = by_id.get(&id);
    let own = me.and_then(|i| i.size).unwrap_or(s.g.slot);
    let Some(ks) = kids.get(&id).filter(|_| !stack.contains(&id)) else {
        if me.is_some_and(|i| i.frame) {
            let min_size = s.g.slot;
            let size = me.and_then(|i| i.size).map(|want| [0, 1].map(|a| want[a].max(min_size[a]))).unwrap_or([s.g.slot[0] * 2.0, s.g.slot[1] * 2.0]);
            s.frames.insert(id, Frame { size, min_size, origin: [0.0, 0.0] });
            s.sizes.insert(id, size);
            return size;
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
    let min_size = [0, 1].map(|a| ((hi[a] - lo[a]) * s.g.scale + 2.0 * pad).max(s.g.slot[a]));
    let (size, origin) = match me.and_then(|i| i.size) {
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
        None => (min_size, [0, 1].map(|a| (lo[a] + hi[a]) / 2.0)),
    };
    s.frames.insert(id, Frame { size, min_size, origin });
    s.sizes.insert(id, size);
    size
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> Id {
        Id(n as u128)
    }
    const G: Geometry = Geometry { slot: [100.0, 80.0], scale: 0.5, pad: 10.0, pads: [0.5, 2.0] };

    fn item(n: u8, parent: Option<u8>, pos: [f64; 2]) -> Item {
        Item { id: id(n), parent: parent.map(id), pos, size: None, pad: None, frame: false }
    }

    #[test]
    fn frame_wraps_children_and_nests() {
        // 框 1 里两张卡：外接框 300 × 80 → 150 + 20 = 170 宽，高 80 × 0.5 + 20 = 60 → 不小于槽 80。
        let s = Spaces::new(&[item(1, None, [0.0, 0.0]), item(2, Some(1), [-100.0, 0.0]), item(3, Some(1), [100.0, 0.0])], G);
        assert_eq!(s.frame(id(1)).unwrap().size, [170.0, 80.0]);
        assert_eq!(s.size(id(2)), [100.0, 80.0]);
        // 局部点 → 根：中心点 (0,0) 落在框中心 (0,0)；(100,0) 落在 50。
        assert_eq!(s.convert(Some(id(1)), None, [100.0, 0.0]), [50.0, 0.0]);
        // 往返不变。
        let back = s.convert(None, Some(id(1)), [50.0, 0.0]);
        assert!((back[0] - 100.0).abs() < 1e-9);
    }

    #[test]
    fn cycle_does_not_hang() {
        let s = Spaces::new(&[item(1, Some(2), [0.0; 2]), item(2, Some(1), [0.0; 2])], G);
        let _ = s.convert(Some(id(1)), None, [1.0, 1.0]);
    }
}
