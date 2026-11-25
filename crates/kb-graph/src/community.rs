//! 社区发现：Louvain 的局部移动 + 聚合，最后把每个社区拆成连通块。
//! 拆连通块是 Leiden 相对 Louvain 的关键保证（社区内部一定连通）；Leiden 的随机细化不做，
//! 换来的是结果完全确定：同一张图永远分出同一组社区，每日整理才稳定（organize.md 退出条件）。
//! 没用现成的库：crates.io 上没有只依赖 std、结果确定的实现，这里不到一百行。

use std::collections::{BTreeMap, HashMap};

/// 无向带权图上的社区，节点是下标 0..n、图已建好（多层枢纽在聚合后的图上反复调用）。`resolution` 越大社区越小（1.0 是标准模块度）。
pub(crate) fn partition(adj: &[BTreeMap<usize, f64>], resolution: f64) -> Vec<Vec<usize>> {
    let orig = adj;
    let mut adj = adj.to_vec();
    // member[i] = 原始节点 i 现在属于哪个（当前层的）超节点。
    let mut member: Vec<usize> = (0..orig.len()).collect();
    loop {
        let comm = local_moving(&adj, resolution);
        let (n, moved) = (comm.iter().max().map_or(0, |m| m + 1), comm.iter().enumerate().any(|(i, c)| *c != i));
        member.iter_mut().for_each(|m| *m = comm[*m]);
        if !moved {
            break;
        }
        let mut next = vec![BTreeMap::new(); n];
        for (i, row) in adj.iter().enumerate() {
            for (j, w) in row {
                *next[comm[i]].entry(comm[*j]).or_default() += w;
            }
        }
        adj = next;
    }
    split_connected(orig, &member)
}

/// 一层的局部移动：按序号挨个试，把节点挪到模块度增益最大的邻居社区，直到一轮没有移动。
/// 返回每个节点的社区编号（重新编成 0..n，按第一次出现的顺序）。
fn local_moving(adj: &[BTreeMap<usize, f64>], res: f64) -> Vec<usize> {
    let degree: Vec<f64> = adj.iter().map(|r| r.values().sum()).collect();
    let m2: f64 = degree.iter().sum();
    let mut comm: Vec<usize> = (0..adj.len()).collect();
    if m2 == 0.0 {
        return comm;
    }
    let mut total = degree.clone();
    loop {
        let mut moved = false;
        for i in 0..adj.len() {
            let mut links: BTreeMap<usize, f64> = BTreeMap::new();
            for (j, w) in &adj[i] {
                if *j != i {
                    *links.entry(comm[*j]).or_default() += w;
                }
            }
            let own = comm[i];
            total[own] -= degree[i];
            let gain = |c: usize, w: f64| w - res * total[c] * degree[i] / m2;
            let mut best = (own, gain(own, links.get(&own).copied().unwrap_or(0.0)));
            for (&c, &w) in &links {
                let g = gain(c, w);
                if g > best.1 + 1e-12 {
                    best = (c, g);
                }
            }
            total[best.0] += degree[i];
            if best.0 != own {
                comm[i] = best.0;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let mut renum = HashMap::new();
    comm.iter().map(|c| { let n = renum.len(); *renum.entry(*c).or_insert(n) }).collect()
}

/// 每个社区在原图上拆成连通块。
fn split_connected(adj: &[BTreeMap<usize, f64>], member: &[usize]) -> Vec<Vec<usize>> {
    let mut seen = vec![false; adj.len()];
    let mut out = Vec::new();
    for s in 0..adj.len() {
        if seen[s] {
            continue;
        }
        seen[s] = true;
        let (mut group, mut stack) = (vec![], vec![s]);
        while let Some(i) = stack.pop() {
            group.push(i);
            for &j in adj[i].keys() {
                if !seen[j] && member[j] == member[s] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        group.sort();
        out.push(group);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 两个三角形中间一条细边：分成两组，再跑一次结果一样。
    #[test]
    fn two_triangles_split_and_repeat() {
        let mut adj: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); 6];
        for (a, b, w) in [(0, 1, 1.0), (1, 2, 1.0), (0, 2, 1.0), (3, 4, 1.0), (4, 5, 1.0), (3, 5, 1.0), (2, 3, 0.2)] {
            adj[a].insert(b, w);
            adj[b].insert(a, w);
        }
        let got = partition(&adj, 1.0);
        assert_eq!(got, vec![vec![0, 1, 2], vec![3, 4, 5]]);
        assert_eq!(partition(&adj, 1.0), got);
    }
}
