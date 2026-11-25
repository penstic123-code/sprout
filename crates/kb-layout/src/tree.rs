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
    let mut walk = Walk { nodes, kids: &kids, gap, width: Vec::new(), extent: vec![0.0; nodes.len()], at: vec![[0.0; 2]; nodes.len()] };
    for &r in &roots {
        walk.measure(r, 0);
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
    kids: &'a [Vec<usize>],
    gap: [f64; 2],
    /// 每一列的宽。
    width: Vec<f64>,
    /// 每个节点的子树占多高：自己的高和子节点总高里大的那个。
    extent: Vec<f64>,
    at: Vec<[f64; 2]>,
}

impl Walk<'_> {
    fn measure(&mut self, i: usize, depth: usize) {
        if self.width.len() <= depth {
            self.width.push(0.0);
        }
        self.width[depth] = self.width[depth].max(self.nodes[i].size[0]);
        let mut total = 0.0;
        for &k in &self.kids[i] {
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
        let kids = self.kids;
        for &k in &kids[i] {
            self.place(k, depth + 1, y, col);
            y += self.extent[k] + self.gap[1];
        }
    }
}
