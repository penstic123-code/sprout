//! 空间几何（design/space-build.md「框的几何」）：从里往外算每个框的外框，和"子 → 父"的坐标变换。
//! 纯函数：输入只有实例的位置、尺寸和设置里的槽，不看主题。kb-command 放卡、kb-scene 画框调的是同一个函数，
//! 所以"框多大"只有一种答案。框的外框每次现算、不存。

use std::collections::HashMap;

use kb_domain::Id;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    /// 一张卡占的格子；没写尺寸的卡按它算，框不小于它。
    pub slot: [f64; 2],
    /// 框里内容缩小的比例（子 → 父）。
    pub scale: f64,
    /// 内容外接框到框边的空隙（父级坐标）。
    pub pad: f64,
}

/// 一个实例：`parent` 是空间父级（枢纽卡的实例），`pos` 是它的中心点，在父级的局部坐标里。
#[derive(Clone, Debug)]
pub struct Item {
    pub id: Id,
    pub parent: Option<Id>,
    pub pos: [f64; 2],
    pub size: Option<[f64; 2]>,
}

/// 有子项的实例才有框。`size` 是框在父级坐标里的大小（中心还是实例的 `pos`），`origin` 是子项局部坐标里落在框中心的那一点。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub size: [f64; 2],
    pub origin: [f64; 2],
}

pub struct Spaces {
    g: Geometry,
    items: HashMap<Id, (Option<Id>, [f64; 2])>,
    sizes: HashMap<Id, [f64; 2]>,
    frames: HashMap<Id, Frame>,
}

/// 空间嵌套深度的上限：万一数据里有环，往上走在这里停下（kb-command 沿父级往上找也用它）。
pub const DEPTH: usize = 64;

impl Spaces {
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

    /// 算出来的大小（框或有尺寸的卡）；这个 id 不在输入里就用 `own`，再没有就是一个槽。
    pub fn size_or(&self, id: Id, own: Option<[f64; 2]>) -> [f64; 2] {
        self.sizes.get(&id).copied().or(own).unwrap_or(self.g.slot)
    }

    pub fn frame(&self, id: Id) -> Option<&Frame> {
        self.frames.get(&id)
    }

    /// 框 `frame` 里的局部点 → 它父级的坐标。
    fn up(&self, frame: Id, p: [f64; 2]) -> [f64; 2] {
        let (f, pos) = (self.frames.get(&frame).map_or([0.0; 2], |f| f.origin), self.items.get(&frame).map_or([0.0; 2], |i| i.1));
        [pos[0] + (p[0] - f[0]) * self.g.scale, pos[1] + (p[1] - f[1]) * self.g.scale]
    }

    fn down(&self, frame: Id, q: [f64; 2]) -> [f64; 2] {
        let (f, pos) = (self.frames.get(&frame).map_or([0.0; 2], |f| f.origin), self.items.get(&frame).map_or([0.0; 2], |i| i.1));
        [f[0] + (q[0] - pos[0]) / self.g.scale, f[1] + (q[1] - pos[1]) / self.g.scale]
    }

    /// 空间 `from` 里的点换算到空间 `to`（None = 根空间）里。
    pub fn convert(&self, from: Option<Id>, to: Option<Id>, p: [f64; 2]) -> [f64; 2] {
        let mut world = p;
        let mut at = from;
        for _ in 0..DEPTH {
            let Some(f) = at else { break };
            world = self.up(f, world);
            at = self.items.get(&f).and_then(|i| i.0);
        }
        let mut chain = Vec::new();
        let mut at = to;
        while let Some(f) = at.filter(|_| chain.len() < DEPTH) {
            chain.push(f);
            at = self.items.get(&f).and_then(|i| i.0);
        }
        chain.iter().rev().fold(world, |q, &f| self.down(f, q))
    }
}

fn measure(id: Id, by_id: &HashMap<Id, &Item>, kids: &HashMap<Id, Vec<&Item>>, s: &mut Spaces, stack: &mut Vec<Id>) -> [f64; 2] {
    if let Some(&z) = s.sizes.get(&id) {
        return z;
    }
    let own = by_id.get(&id).and_then(|i| i.size).unwrap_or(s.g.slot);
    let Some(ks) = kids.get(&id).filter(|_| !stack.contains(&id)) else {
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
    let size = [0, 1].map(|a| ((hi[a] - lo[a]) * s.g.scale + 2.0 * s.g.pad).max(s.g.slot[a]));
    s.frames.insert(id, Frame { size, origin: [0, 1].map(|a| (lo[a] + hi[a]) / 2.0) });
    s.sizes.insert(id, size);
    size
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u8) -> Id {
        Id(n as u128)
    }
    const G: Geometry = Geometry { slot: [100.0, 80.0], scale: 0.5, pad: 10.0 };

    fn item(n: u8, parent: Option<u8>, pos: [f64; 2]) -> Item {
        Item { id: id(n), parent: parent.map(id), pos, size: None }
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
