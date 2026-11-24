//! 力导向（Fruchterman–Reingold 的增量版）：节点互相排斥、边把两头拉近，
//! 另外每个节点被一根弹簧拴在旧位置上——位移有成本，整理一次不会把熟悉的白板打乱。
//! 钉住的节点参与受力计算但不动。确定性：同样的输入永远同样的输出（重合的节点按 id 错开）。

use std::collections::HashMap;

use kb_domain::Id;

use crate::{Input, Layout};

pub struct Force;

/// 迭代次数。和外观无关的算法常数，不进主题。
const ROUNDS: usize = 120;
/// 每轮步长上限的衰减（模拟退火的冷却）。
const COOL: f64 = 0.96;
/// 拴回旧位置的弹簧强度（相对边的拉力）。
const ANCHOR: f64 = 0.04;

impl Layout for Force {
    fn name(&self) -> &str {
        "force"
    }

    fn run(&self, input: &Input) -> Vec<(Id, [f64; 2])> {
        let n = input.nodes.len();
        let k = input.spacing;
        let index: HashMap<Id, usize> = input.nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let edges: Vec<(usize, usize, f64)> =
            input.edges.iter().filter_map(|e| Some((*index.get(&e.a)?, *index.get(&e.b)?, e.weight))).filter(|(a, b, _)| a != b).collect();
        let home: Vec<[f64; 2]> = input.nodes.iter().map(|n| n.pos).collect();
        let mut pos = home.clone();
        let mut temp = k;
        for _ in 0..ROUNDS {
            let mut push = vec![[0.0f64; 2]; n];
            for i in 0..n {
                for j in i + 1..n {
                    let (mut dx, mut dy) = (pos[i][0] - pos[j][0], pos[i][1] - pos[j][1]);
                    if dx == 0.0 && dy == 0.0 {
                        // 重合：按两个 id 的哈希给一个固定的方向。
                        let a = ((input.nodes[i].id.seed() ^ input.nodes[j].id.seed()) % 6283) as f64 / 1000.0;
                        (dx, dy) = (a.cos(), a.sin());
                    }
                    let f = k * k / (dx * dx + dy * dy).max(1e-6);
                    push[i] = [push[i][0] + dx * f, push[i][1] + dy * f];
                    push[j] = [push[j][0] - dx * f, push[j][1] - dy * f];
                }
            }
            for &(a, b, w) in &edges {
                let (dx, dy) = (pos[a][0] - pos[b][0], pos[a][1] - pos[b][1]);
                let f = dx.hypot(dy) * w / k;
                push[a] = [push[a][0] - dx * f, push[a][1] - dy * f];
                push[b] = [push[b][0] + dx * f, push[b][1] + dy * f];
            }
            for i in 0..n {
                if input.nodes[i].pinned {
                    continue;
                }
                let p = [push[i][0] + (home[i][0] - pos[i][0]) * ANCHOR * k, push[i][1] + (home[i][1] - pos[i][1]) * ANCHOR * k];
                let len = p[0].hypot(p[1]);
                if len > 0.0 {
                    let step = len.min(temp);
                    pos[i] = [pos[i][0] + p[0] / len * step, pos[i][1] + p[1] / len * step];
                }
            }
            temp *= COOL;
        }
        input.nodes.iter().zip(pos).filter(|(n, _)| !n.pinned).map(|(n, p)| (n.id, p)).collect()
    }
}
