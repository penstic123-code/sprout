//! 树状图排布（design/space.md 规则 5）：从左往右长，一层一列，同层上下排开，父节点在它的子节点中间。
//! 纯函数：输入每个节点的尺寸和父节点，输出中心坐标；不碰快照。哪些节点进来（两层）由调用方定。

use std::collections::HashMap;

use kb_domain::Id;

pub struct Node {
    pub id: Id,
    /// 父节点（不在输入里的当根）。
    pub parent: Option<Id>,
    pub size: [f64; 2],
}

/// 输入顺序就是兄弟的上下顺序。gap = [列间距, 行间距]。整棵树（森林）的左上角在原点，返回每个节点的中心。
/// 顺着父节点走不到根的（父节点连成了圈）也当根排出来，不会留在原点。
pub fn run(nodes: &[Node], gap: [f64; 2]) -> Vec<(Id, [f64; 2])> {
    let index: HashMap<Id, usize> = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut roots = Vec::new();
    for (i, n) in nodes.iter().enumerate() {
        match n.parent.and_then(|p| index.get(&p)) {
            Some(&p) => kids[p].push(i),
            None => roots.push(i),
        }
    }
    let mut walk = Walk { nodes, kids, gap, width: Vec::new(), extent: vec![0.0; nodes.len()], at: vec![[0.0; 2]; nodes.len()], seen: vec![false; nodes.len()] };
    for &r in &roots {
        walk.measure(r, 0);
    }
    // 圈里的节点：按输入顺序，量到哪个就把它当根。
    for i in 0..nodes.len() {
        if !walk.seen[i] {
            roots.push(i);
            walk.measure(i, 0);
        }
    }
    // 每列的中心 x：列宽取这一列最宽的，一列接一列。
    let mut left = 0.0;
    let col: Vec<f64> = walk.width.iter().map(|w| { let c = left + w / 2.0; left += w + gap[0]; c }).collect();
    let mut y = 0.0;
    for &r in &roots {
        walk.place(r, 0, y, &col);
        y += walk.extent[r] + gap[1];
    }
    nodes.iter().zip(walk.at).map(|(n, p)| (n.id, p)).collect()
}

struct Walk<'a> {
    nodes: &'a [Node],
    kids: Vec<Vec<usize>>,
    gap: [f64; 2],
    /// 每一列的宽。
    width: Vec<f64>,
    /// 每个节点的子树占多高：自己的高和子节点总高里大的那个。
    extent: Vec<f64>,
    at: Vec<[f64; 2]>,
    /// 已经量过（排进了某棵树）。
    seen: Vec<bool>,
}

impl Walk<'_> {
    fn measure(&mut self, i: usize, depth: usize) {
        self.seen[i] = true;
        if self.width.len() <= depth {
            self.width.push(0.0);
        }
        self.width[depth] = self.width[depth].max(self.nodes[i].size[0]);
        // 已经量过的子节点（圈）不再进，也不算它的子。
        let seen = &self.seen;
        self.kids[i].retain(|&k| !seen[k]);
        let mut total = 0.0;
        for n in 0..self.kids[i].len() {
            let k = self.kids[i][n];
            self.measure(k, depth + 1);
            total += self.extent[k] + self.gap[1];
        }
        self.extent[i] = self.nodes[i].size[1].max(total - self.gap[1]);
    }

    /// 子树占 [top, top + extent]：自己在正中，子节点在这一段里居中排下来。
    fn place(&mut self, i: usize, depth: usize, top: f64, col: &[f64]) {
        let extent = self.extent[i];
        self.at[i] = [col[depth], top + extent / 2.0];
        let total: f64 = self.kids[i].iter().map(|&k| self.extent[k] + self.gap[1]).sum::<f64>() - self.gap[1];
        let mut y = top + (extent - total) / 2.0;
        for n in 0..self.kids[i].len() {
            let k = self.kids[i][n];
            self.place(k, depth + 1, y, col);
            y += self.extent[k] + self.gap[1];
        }
    }
}
