//! 一块白板摊平到 JSON Canvas 的一个坐标系里（design/export.md 第 4 节「坐标」）。
//! 白板上每个框是自己的坐标系、从外面看缩小 `[space] scale`；照搬缩放，框里的卡在 Obsidian 里小得读不了。
//! 所以摊开：卡保持原大，框 = 子项摊开后的外接框 + 留白；每个空间的局部坐标乘一个倍数 k
//! （这个空间里"子项摊开后的大小 / 子项在白板上的大小"的最大值，不小于 1）。中心距离放大 k 倍、半宽最多放大 k 倍，
//! 原来不重叠的仍不重叠，相对位置不变。只有这一条规则，不另做布局。

use std::collections::HashMap;

use kb_domain::{Id, Instance, Snapshot};
use kb_layout::space::{Geometry, Spaces};

/// 摊开后的一个实例：中心和大小都在画布坐标里。按从外往里的顺序给出（框在前，框里的子项紧跟在后）。
pub struct Placed<'a> {
    pub inst: &'a Instance,
    pub centre: [f64; 2],
    pub size: [f64; 2],
    /// 有子项（框）。
    pub frame: bool,
}

/// 一个框摊开后：大小、里面坐标乘的倍数、里面落在框中心的那一点（乘过倍数的局部坐标）。
#[derive(Clone, Copy)]
struct Open {
    size: [f64; 2],
    k: f64,
    centre: [f64; 2],
}

struct Flat<'a> {
    spaces: &'a Spaces,
    g: Geometry,
    kids: HashMap<Id, Vec<&'a Instance>>,
    open: HashMap<Id, Open>,
}

/// 白板 `region` 上全部实例，摊开后的位置。从根空间往里走：每个实例只有一个父级，从根走到的就是一棵树，
/// 父级链成环的实例走不到（白板上本来也画不出来）。
pub fn board<'a>(snap: &'a Snapshot, region: Id, spaces: &'a Spaces, g: Geometry) -> Vec<Placed<'a>> {
    let mut kids: HashMap<Id, Vec<&Instance>> = HashMap::new();
    let mut roots = Vec::new();
    for i in snap.instances.iter().filter(|i| i.region == region) {
        match i.parent {
            Some(p) => kids.entry(p).or_default().push(i),
            None => roots.push(i),
        }
    }
    let mut f = Flat { spaces, g, kids, open: HashMap::new() };
    let (k, _) = f.spread(&roots);
    let mut out = Vec::new();
    f.place(&roots, k, [0.0; 2], &mut out);
    out
}

impl<'a> Flat<'a> {
    /// 一个实例摊开后的大小：卡是它在白板上的大小，框按里面摊开后算。
    fn size(&mut self, i: &Instance) -> [f64; 2] {
        self.frame(i).map_or_else(|| self.spaces.size(i.id), |o| o.size)
    }

    fn frame(&mut self, i: &Instance) -> Option<Open> {
        if let Some(o) = self.open.get(&i.id) {
            return Some(*o);
        }
        let kids = self.kids.get(&i.id)?.clone();
        let (k, [lo, hi]) = self.spread(&kids);
        let pad = self.g.pad_for(i.pad);
        let o = Open { size: [0, 1].map(|a| (hi[a] - lo[a] + 2.0 * pad).max(self.g.slot[a])), k, centre: [0, 1].map(|a| (lo[a] + hi[a]) / 2.0) };
        self.open.insert(i.id, o);
        Some(o)
    }

    /// 一个空间里的子项：倍数 k，和乘过 k 之后子项摊开的外接框 [lo, hi]。
    fn spread(&mut self, items: &[&Instance]) -> (f64, [[f64; 2]; 2]) {
        let sizes: Vec<[f64; 2]> = items.iter().map(|i| self.size(i)).collect();
        let k = items.iter().zip(&sizes).flat_map(|(i, e)| {
            let a = self.spaces.size(i.id);
            [e[0] / a[0], e[1] / a[1]]
        });
        let k = k.fold(1.0, f64::max);
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for (i, e) in items.iter().zip(&sizes) {
            for a in 0..2 {
                lo[a] = lo[a].min(k * i.pos[a] - e[a] / 2.0);
                hi[a] = hi[a].max(k * i.pos[a] + e[a] / 2.0);
            }
        }
        (k, [lo, hi])
    }

    /// 子项的画布中心 = offset + k × 局部坐标；框里的再往里一层。
    fn place(&mut self, items: &[&'a Instance], k: f64, offset: [f64; 2], out: &mut Vec<Placed<'a>>) {
        for &i in items {
            let centre = [0, 1].map(|a| offset[a] + k * i.pos[a]);
            let open = self.frame(i);
            out.push(Placed { inst: i, centre, size: open.map_or_else(|| self.spaces.size(i.id), |o| o.size), frame: open.is_some() });
            if let (Some(o), Some(kids)) = (open, self.kids.get(&i.id).cloned()) {
                self.place(&kids, o.k, [0, 1].map(|a| centre[a] - o.centre[a]), out);
            }
        }
    }
}
