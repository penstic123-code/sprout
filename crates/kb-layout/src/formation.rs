//! 结构化阵型排布：纯函数，按真实宽高与可选树父级把一组卡片排成对齐、不重叠的阵型（树、流、网格、看板列）。
//! 整体外接框中心归零到 `[0.0, 0.0]`，附带总外接 `[宽, 高]`；不碰快照、不写库，零主题或设置字面量。

use kb_domain::Id;

use crate::tree;

/// 一个参与排阵型的条目：真实宽高与可选的树父级。
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub id: Id,
    pub size: [f64; 2],
    pub parent: Option<Id>,
}

/// 结构化阵型种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 从左往右生长的层级树（一层一列，父节点垂直居中于子树）。
    TreeLr,
    /// 按主题分组，组内和组间分别换行。
    Topics,
    /// 从上往下生长的总分树（一层一行，父节点水平居中于子树）。
    TreeTb,
    /// 按输入顺序从左往右的步骤流；`cols` 为 Some(c) 时每满 c 个折到下一行（各行左缘对齐，同行中心对齐）。
    Flow { cols: Option<usize> },
    /// 横平竖直对齐的网格墙：`cols` 为 None 时取 `ceil(sqrt(n))` 列；每列宽取该列最宽项，每行高取该行最高项。
    Grid { cols: Option<usize> },
}

/// 排布结果：整体外接框的中心已归零到 `[0.0, 0.0]`，`size` 是整组阵型的总外接 `[宽, 高]`。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Out {
    pub positions: Vec<(Id, [f64; 2])>,
    pub size: [f64; 2],
}

/// 按指定阵型与间距 `gap = [列间距, 行间距]` 排布 `items`，整体外接框中心归零到 `[0.0, 0.0]`。
pub fn run(kind: Kind, items: &[Item], gap: [f64; 2]) -> Out {
    if items.is_empty() {
        return Out::default();
    }
    let gap = non_neg(gap);
    let sizes: Vec<[f64; 2]> = items.iter().map(|i| non_neg(i.size)).collect();
    let positions = match kind {
        Kind::Topics => topics(items, &sizes, gap),
        Kind::TreeLr => run_tree(items, &sizes, gap, false),
        Kind::TreeTb => run_tree(items, &sizes, gap, true),
        Kind::Flow { cols } => run_flow(items, &sizes, gap, cols),
        Kind::Grid { cols } => run_grid(items, &sizes, gap, cols),
    };
    recenter(positions, &sizes)
}

/// 将一组条目沿竖直方向堆叠成一列（水平居中于 `x = 0.0`，相邻项间距 `row_gap`），整体外接框中心归零到 `[0.0, 0.0]`。
pub fn stack_column(items: &[(Id, [f64; 2])], row_gap: f64) -> Out {
    if items.is_empty() {
        return Out::default();
    }
    let gap = row_gap.max(0.0);
    let sizes: Vec<[f64; 2]> = items.iter().map(|(_, s)| non_neg(*s)).collect();
    let mut cursor_y = 0.0;
    let positions = items
        .iter()
        .zip(&sizes)
        .map(|(&(id, _), &[_, h])| {
            let center_y = cursor_y + h / 2.0;
            cursor_y += h + gap;
            (id, [0.0, center_y])
        })
        .collect();
    recenter(positions, &sizes)
}

/// 将一组列外框从左往右并排（相邻间距 `col_gap`），顶边对齐，整体外接框中心归零到 `[0.0, 0.0]`。
pub fn align_columns_top(boxes: &[(Id, [f64; 2])], col_gap: f64) -> Out {
    if boxes.is_empty() {
        return Out::default();
    }
    let gap = col_gap.max(0.0);
    let sizes: Vec<[f64; 2]> = boxes.iter().map(|(_, s)| non_neg(*s)).collect();
    let mut cursor_x = 0.0;
    let positions = boxes
        .iter()
        .zip(&sizes)
        .map(|(&(id, _), &[w, h])| {
            let center_x = cursor_x + w / 2.0;
            cursor_x += w + gap;
            (id, [center_x, h / 2.0])
        })
        .collect();
    recenter(positions, &sizes)
}

/// 将排布结果里的每个坐标整体平移 `offset`（不改变 `size`）。
pub fn shift(out: &mut Out, offset: [f64; 2]) {
    for (_, pos) in &mut out.positions {
        pos[0] += offset[0];
        pos[1] += offset[1];
    }
}

fn non_neg(v: [f64; 2]) -> [f64; 2] {
    [v[0].max(0.0), v[1].max(0.0)]
}

/// 复用 `tree::run`：竖向树只把宽高、间距与输出坐标转置，直接继承环保护、多根森林与子树包络居中。
fn run_tree(items: &[Item], sizes: &[[f64; 2]], gap: [f64; 2], transpose: bool) -> Vec<(Id, [f64; 2])> {
    let swap = |v: [f64; 2]| if transpose { [v[1], v[0]] } else { v };
    // 无父子关系时树算法会把独立根堆成一条线。按内容尺寸分行，保留输入顺序。
    if items.len() >= 4 && items.iter().all(|i| i.parent.is_none()) {
        return run_grid(items, sizes, gap, None);
    }
    let nodes: Vec<tree::Node> = items
        .iter()
        .zip(sizes)
        .map(|(item, &size)| tree::Node { id: item.id, parent: item.parent, size: swap(size) })
        .collect();
    let mut placed = tree::run(&nodes, swap(gap));
    if transpose {
        for (_, pos) in &mut placed {
            *pos = [pos[1], pos[0]];
        }
    }
    placed
}

fn topics(items: &[Item], sizes: &[[f64; 2]], gap: [f64; 2]) -> Vec<(Id, [f64; 2])> {
    use std::collections::HashMap;
    let index: HashMap<_, _> = items.iter().enumerate().map(|(i, item)| (item.id, i)).collect();
    let mut children = vec![Vec::new(); items.len()];
    let mut roots = Vec::new();
    for (i, item) in items.iter().enumerate() {
        match item.parent.and_then(|p| index.get(&p)) {
            Some(&parent) if parent != i => children[parent].push(i),
            _ => roots.push(i),
        }
    }
    if roots.is_empty() || roots.len() == items.len() {
        return run_grid(items, sizes, gap, None);
    }
    // 单一总题单独置顶，多棵树各自成组。环和孤立节点也须恰好排一次。
    let mut seen = vec![false; items.len()];
    let mut positions = vec![[0.0; 2]; items.len()];
    let mut top = 0.0;
    if roots.len() == 1 && children[roots[0]].len() > 1 {
        let root = roots[0];
        seen[root] = true;
        positions[root][1] = sizes[root][1] / 2.0;
        top = sizes[root][1] + gap[1];
        roots = children[root].clone();
    }
    let mut blocks = Vec::new();
    let mut groups = Vec::new();
    for head in roots.into_iter().chain(0..items.len()) {
        if seen[head] { continue; }
        seen[head] = true;
        let mut members = vec![head];
        let mut cursor = 0;
        while cursor < members.len() {
            for &j in &children[members[cursor]] {
                if !seen[j] { seen[j] = true; members.push(j); }
            }
            cursor += 1;
        }
        let cards: Vec<_> = members[1..].iter().map(|&i| items[i]).collect();
        let grid = run(Kind::Grid { cols: None }, &cards, gap);
        let [w, h] = sizes[head];
        positions[head] = [0.0, h / 2.0];
        for &(id, [x, y]) in &grid.positions {
            positions[index[&id]] = [x, h + gap[1] + grid.size[1] / 2.0 + y];
        }
        let height = if cards.is_empty() { h } else { h + gap[1] + grid.size[1] };
        blocks.push(Item { id: items[head].id, size: [w.max(grid.size[0]), height], parent: None });
        groups.push(members);
    }
    let wall = run(Kind::Grid { cols: None }, &blocks, gap.map(|g| g * 2.0));
    for ((members, block), (_, [x, y])) in groups.iter().zip(&blocks).zip(wall.positions) {
        for &i in members {
            positions[i][0] += x;
            positions[i][1] += top + y + (wall.size[1] - block.size[1]) / 2.0;
        }
    }
    items.iter().zip(positions).map(|(item, pos)| (item.id, pos)).collect()
}

fn run_flow(items: &[Item], sizes: &[[f64; 2]], gap: [f64; 2], cols: Option<usize>) -> Vec<(Id, [f64; 2])> {
    let per_row = cols.map_or(items.len().max(1), |c| c.max(1));
    let mut out = Vec::with_capacity(items.len());
    let mut cursor_y = 0.0;
    for (row_items, row_sizes) in items.chunks(per_row).zip(sizes.chunks(per_row)) {
        let row_h = row_sizes.iter().map(|s| s[1]).fold(0.0_f64, f64::max);
        let center_y = cursor_y + row_h / 2.0;
        let mut cursor_x = 0.0;
        for (item, &[w, _]) in row_items.iter().zip(row_sizes) {
            out.push((item.id, [cursor_x + w / 2.0, center_y]));
            cursor_x += w + gap[0];
        }
        cursor_y += row_h + gap[1];
    }
    out
}

fn run_grid(items: &[Item], sizes: &[[f64; 2]], gap: [f64; 2], cols: Option<usize>) -> Vec<(Id, [f64; 2])> {
    let cols = cols.unwrap_or_else(|| (items.len() as f64).sqrt().ceil() as usize).max(1);
    let rows = items.len().div_ceil(cols);
    let mut col_w = vec![0.0_f64; cols];
    let mut row_h = vec![0.0_f64; rows];
    for (idx, &[w, h]) in sizes.iter().enumerate() {
        let (r, c) = (idx / cols, idx % cols);
        col_w[c] = col_w[c].max(w);
        row_h[r] = row_h[r].max(h);
    }
    let col_center = axis_centers(&col_w, gap[0]);
    let row_center = axis_centers(&row_h, gap[1]);
    items
        .iter()
        .enumerate()
        .map(|(idx, item)| (item.id, [col_center[idx % cols], row_center[idx / cols]]))
        .collect()
}

fn axis_centers(spans: &[f64], gap: f64) -> Vec<f64> {
    let mut cursor = 0.0;
    spans
        .iter()
        .map(|&span| {
            let center = cursor + span / 2.0;
            cursor += span + gap;
            center
        })
        .collect()
}

fn recenter(positions: Vec<(Id, [f64; 2])>, sizes: &[[f64; 2]]) -> Out {
    if positions.is_empty() {
        return Out::default();
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for ((_, pos), size) in positions.iter().zip(sizes) {
        for a in 0..2 {
            let half = size[a] / 2.0;
            lo[a] = lo[a].min(pos[a] - half);
            hi[a] = hi[a].max(pos[a] + half);
        }
    }
    let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let size = [hi[0] - lo[0], hi[1] - lo[1]];
    let positions = positions.into_iter().map(|(id, p)| (id, [p[0] - center[0], p[1] - center[1]])).collect();
    Out { positions, size }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::Rect;

    fn id(n: u8) -> Id {
        Id(n as u128)
    }

    fn item(n: u8, w: f64, h: f64, parent: Option<u8>) -> Item {
        Item { id: id(n), size: [w, h], parent: parent.map(id) }
    }

    fn pos_of(out: &Out, n: u8) -> [f64; 2] {
        out.positions.iter().find(|p| p.0 == id(n)).expect("应包含该条目").1
    }

    fn assert_near(a: f64, b: f64, msg: &str) {
        assert!((a - b).abs() < 1e-6, "{msg}: {a} vs {b}");
    }

    fn assert_centered_bbox(out: &Out, sizes: &[(Id, [f64; 2])]) {
        assert_eq!(out.positions.len(), sizes.len());
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for ((pid, pos), (sid, s)) in out.positions.iter().zip(sizes) {
            assert_eq!(pid, sid);
            for a in 0..2 {
                lo[a] = lo[a].min(pos[a] - s[a] / 2.0);
                hi[a] = hi[a].max(pos[a] + s[a] / 2.0);
            }
        }
        assert_near((lo[0] + hi[0]) / 2.0, 0.0, "外接框水平中心应归零");
        assert_near((lo[1] + hi[1]) / 2.0, 0.0, "外接框竖直中心应归零");
        assert_near(hi[0] - lo[0], out.size[0], "外接框宽度应一致");
        assert_near(hi[1] - lo[1], out.size[1], "外接框高度应一致");
    }

    fn assert_clear(out: &Out, sizes: &[(Id, [f64; 2])], min_gap: f64) {
        let rects: Vec<Rect> = out.positions.iter().zip(sizes).map(|(&(_, c), &(_, s))| Rect { c, s }).collect();
        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                assert!(
                    !rects[i].overlaps(&rects[j], min_gap - 1e-6),
                    "卡片 {i} 与 {j} 重叠或间距不足: {:?} vs {:?}, min_gap={min_gap}",
                    rects[i],
                    rects[j]
                );
            }
        }
    }

    #[test]
    fn empty_and_single_item() {
        for kind in [Kind::TreeLr, Kind::TreeTb, Kind::Flow { cols: None }, Kind::Flow { cols: Some(2) }, Kind::Grid { cols: None }] {
            assert_eq!(run(kind, &[], [20.0, 16.0]), Out::default());
        }
        assert_eq!(stack_column(&[], 12.0), Out::default());
        assert_eq!(align_columns_top(&[], 12.0), Out::default());

        let single = [item(1, 140.0, 72.0, None)];
        for kind in [Kind::TreeLr, Kind::TreeTb, Kind::Flow { cols: None }, Kind::Grid { cols: None }] {
            let out = run(kind, &single, [20.0, 16.0]);
            assert_eq!(out.positions, vec![(id(1), [0.0, 0.0])]);
            assert_eq!(out.size, [140.0, 72.0]);
        }
        assert_eq!(stack_column(&[(id(1), [140.0, 72.0])], 12.0).positions, vec![(id(1), [0.0, 0.0])]);
        assert_eq!(align_columns_top(&[(id(1), [140.0, 72.0])], 12.0).positions, vec![(id(1), [0.0, 0.0])]);

        // 负尺寸和负间距按零夹紧，不产生 NaN 或倒挂。
        let clamped = run(Kind::Flow { cols: None }, &[item(1, -10.0, 30.0, None), item(2, 40.0, -5.0, None)], [-8.0, -4.0]);
        assert_centered_bbox(&clamped, &[(id(1), [0.0, 30.0]), (id(2), [40.0, 0.0])]);
        assert_clear(&clamped, &[(id(1), [0.0, 30.0]), (id(2), [40.0, 0.0])], 0.0);
    }

    fn forest_fixture() -> Vec<Item> {
        vec![
            item(1, 140.0, 60.0, None),
            item(2, 100.0, 40.0, Some(1)),
            item(3, 180.0, 110.0, Some(1)),
            item(4, 120.0, 50.0, Some(1)),
            item(5, 90.0, 70.0, Some(3)),
            item(6, 110.0, 80.0, Some(3)),
            item(7, 160.0, 90.0, None),
            item(8, 130.0, 50.0, Some(7)),
        ]
    }

    #[test]
    fn tree_lr_heterogeneous_forest_and_centering() {
        let items = forest_fixture();
        let gap = [24.0, 16.0];
        let out = run(Kind::TreeLr, &items, gap);
        let sizes: Vec<(Id, [f64; 2])> = items.iter().map(|i| (i.id, i.size)).collect();
        assert_centered_bbox(&out, &sizes);
        assert_clear(&out, &sizes, gap[0].min(gap[1]));

        // 深度列从左往右，同层水平中心对齐。
        assert!(pos_of(&out, 1)[0] < pos_of(&out, 2)[0]);
        assert_near(pos_of(&out, 2)[0], pos_of(&out, 3)[0], "同层 x 对齐");
        assert_near(pos_of(&out, 3)[0], pos_of(&out, 4)[0], "同层 x 对齐");
        assert!(pos_of(&out, 3)[0] < pos_of(&out, 5)[0]);
        assert_near(pos_of(&out, 5)[0], pos_of(&out, 6)[0], "同层 x 对齐");

        // 兄弟从上往下，第二棵根树在第一棵下面。
        assert!(pos_of(&out, 2)[1] < pos_of(&out, 3)[1]);
        assert!(pos_of(&out, 3)[1] < pos_of(&out, 4)[1]);
        assert!(pos_of(&out, 5)[1] < pos_of(&out, 6)[1]);
        assert!(pos_of(&out, 4)[1] < pos_of(&out, 7)[1]);

        // 父节点垂直居中于子树包络。
        let sub3_mid = ((pos_of(&out, 5)[1] - 70.0 / 2.0) + (pos_of(&out, 6)[1] + 80.0 / 2.0)) / 2.0;
        assert_near(pos_of(&out, 3)[1], sub3_mid, "父节点 3 垂直居中于子节点 5/6");
        let sub1_mid = ((pos_of(&out, 2)[1] - 40.0 / 2.0) + (pos_of(&out, 4)[1] + 50.0 / 2.0)) / 2.0;
        assert_near(pos_of(&out, 1)[1], sub1_mid, "根节点 1 垂直居中于子树");
        assert_near(pos_of(&out, 7)[1], pos_of(&out, 8)[1], "单子根节点 7 与子节点 8 垂直同心");
    }

    #[test]
    fn tree_tb_heterogeneous_forest_and_centering() {
        let items = forest_fixture();
        let gap = [20.0, 28.0];
        let out = run(Kind::TreeTb, &items, gap);
        let sizes: Vec<(Id, [f64; 2])> = items.iter().map(|i| (i.id, i.size)).collect();
        assert_centered_bbox(&out, &sizes);
        assert_clear(&out, &sizes, gap[0].min(gap[1]));

        // 深度从上往下，同层竖直中心对齐。
        assert!(pos_of(&out, 1)[1] < pos_of(&out, 2)[1]);
        assert_near(pos_of(&out, 2)[1], pos_of(&out, 3)[1], "同层 y 对齐");
        assert_near(pos_of(&out, 3)[1], pos_of(&out, 4)[1], "同层 y 对齐");
        assert!(pos_of(&out, 3)[1] < pos_of(&out, 5)[1]);
        assert_near(pos_of(&out, 5)[1], pos_of(&out, 6)[1], "同层 y 对齐");

        // 兄弟从左往右，第二棵根树在第一棵右边。
        assert!(pos_of(&out, 2)[0] < pos_of(&out, 3)[0]);
        assert!(pos_of(&out, 3)[0] < pos_of(&out, 4)[0]);
        assert!(pos_of(&out, 5)[0] < pos_of(&out, 6)[0]);
        assert!(pos_of(&out, 4)[0] < pos_of(&out, 7)[0]);

        // 父节点水平居中于子树包络。
        let sub3_mid = ((pos_of(&out, 5)[0] - 90.0 / 2.0) + (pos_of(&out, 6)[0] + 110.0 / 2.0)) / 2.0;
        assert_near(pos_of(&out, 3)[0], sub3_mid, "父节点 3 水平居中于子节点 5/6");
        let sub1_mid = ((pos_of(&out, 2)[0] - 100.0 / 2.0) + (pos_of(&out, 4)[0] + 120.0 / 2.0)) / 2.0;
        assert_near(pos_of(&out, 1)[0], sub1_mid, "根节点 1 水平居中于子树");
        assert_near(pos_of(&out, 7)[0], pos_of(&out, 8)[0], "单子根节点 7 与子节点 8 水平同心");
    }

    #[test]
    fn tree_cycles_do_not_overlap() {
        let items = vec![
            item(1, 100.0, 60.0, Some(2)),
            item(2, 120.0, 50.0, Some(1)),
            item(3, 90.0, 40.0, Some(3)),
            item(4, 110.0, 70.0, None),
            item(5, 80.0, 45.0, Some(4)),
        ];
        let sizes: Vec<(Id, [f64; 2])> = items.iter().map(|i| (i.id, i.size)).collect();
        let gap = [18.0, 18.0];
        for kind in [Kind::TreeLr, Kind::TreeTb] {
            let out = run(kind, &items, gap);
            assert_centered_bbox(&out, &sizes);
            assert_clear(&out, &sizes, 18.0);
        }
    }

    #[test]
    fn flow_single_and_wrapped_rows() {
        let row_items = [item(1, 80.0, 40.0, None), item(2, 120.0, 90.0, None), item(3, 60.0, 50.0, None)];
        let row_sizes: Vec<(Id, [f64; 2])> = row_items.iter().map(|i| (i.id, i.size)).collect();
        let single = run(Kind::Flow { cols: None }, &row_items, [15.0, 20.0]);
        assert_centered_bbox(&single, &row_sizes);
        assert_clear(&single, &row_sizes, 15.0);
        assert_near(single.size[0], 80.0 + 15.0 + 120.0 + 15.0 + 60.0, "单行总宽");
        assert_near(single.size[1], 90.0, "单行总高");
        for n in [1, 2, 3] {
            assert_near(pos_of(&single, n)[1], 0.0, "同行中心对齐");
        }

        let items = [
            item(1, 100.0, 40.0, None),
            item(2, 80.0, 80.0, None),
            item(3, 120.0, 60.0, None),
            item(4, 150.0, 50.0, None),
            item(5, 70.0, 30.0, None),
        ];
        let sizes: Vec<(Id, [f64; 2])> = items.iter().map(|i| (i.id, i.size)).collect();
        let gap = [12.0, 18.0];
        let wrapped = run(Kind::Flow { cols: Some(3) }, &items, gap);
        assert_centered_bbox(&wrapped, &sizes);
        assert_clear(&wrapped, &sizes, 12.0);
        // 第 1 行和第 2 行左缘对齐于外接框最左边。
        let left0 = pos_of(&wrapped, 1)[0] - 100.0 / 2.0;
        let left1 = pos_of(&wrapped, 4)[0] - 150.0 / 2.0;
        assert_near(left0, left1, "折行后各行左缘对齐");
        assert_near(left0, -wrapped.size[0] / 2.0, "左缘贴外接框左边");
        // 同行中心 y 一致，跨行间距 18。
        assert_near(pos_of(&wrapped, 1)[1], pos_of(&wrapped, 2)[1], "第 1 行中心对齐");
        assert_near(pos_of(&wrapped, 2)[1], pos_of(&wrapped, 3)[1], "第 1 行中心对齐");
        assert_near(pos_of(&wrapped, 4)[1], pos_of(&wrapped, 5)[1], "第 2 行中心对齐");
        let row0_bottom = pos_of(&wrapped, 2)[1] + 80.0 / 2.0;
        let row1_top = pos_of(&wrapped, 4)[1] - 50.0 / 2.0;
        assert_near(row1_top - row0_bottom, 18.0, "折行后行间距");
    }

    #[test]
    fn topics_keep_every_card_and_reduce_tall_tree_height() {
        let mut items = vec![item(1, 310.0, 160.0, None)];
        for i in 2..=9 { items.push(item(i, 270.0, 170.0, Some(1))); }
        for i in 10..=41 { items.push(item(i, 290.0, 140.0 + f64::from(i), Some(2 + i % 8))); }
        let gap = [35.0, 28.0];
        let out = run(Kind::Topics, &items, gap);
        assert_eq!(out.positions.len(), items.len());
        assert!(out.size[1] < run(Kind::TreeLr, &items, gap).size[1]);
        assert_clear(&out, &items.iter().map(|i| (i.id, i.size)).collect::<Vec<_>>(), 28.0);
    }

    #[test]
    fn unrelated_roots_wrap_into_rows() {
        let items: Vec<_> = (1..=9).map(|i| item(i, 340.0, 160.0, None)).collect();
        let out = run(Kind::TreeLr, &items, [20.0, 20.0]);
        assert!(pos_of(&out, 1)[0] < pos_of(&out, 2)[0]);
        assert!(pos_of(&out, 1)[1] < pos_of(&out, 4)[1]);
    }

    #[test]
    fn grid_heterogeneous_sizes_aligned() {
        let items = [
            item(1, 100.0, 40.0, None),
            item(2, 160.0, 70.0, None),
            item(3, 80.0, 50.0, None),
            item(4, 140.0, 90.0, None),
            item(5, 110.0, 30.0, None),
        ];
        let sizes: Vec<(Id, [f64; 2])> = items.iter().map(|i| (i.id, i.size)).collect();
        let gap = [14.0, 14.0];
        // cols = None 且 n = 5 -> ceil(sqrt(5)) = 3 列，2 行。
        let out = run(Kind::Grid { cols: None }, &items, gap);
        assert_centered_bbox(&out, &sizes);
        assert_clear(&out, &sizes, 14.0);

        // 同列水平中心对齐、同行竖直中心对齐。
        assert_near(pos_of(&out, 1)[0], pos_of(&out, 4)[0], "第 0 列中心对齐");
        assert_near(pos_of(&out, 2)[0], pos_of(&out, 5)[0], "第 1 列中心对齐");
        assert_near(pos_of(&out, 1)[1], pos_of(&out, 2)[1], "第 0 行中心对齐");
        assert_near(pos_of(&out, 2)[1], pos_of(&out, 3)[1], "第 0 行中心对齐");
        assert_near(pos_of(&out, 4)[1], pos_of(&out, 5)[1], "第 1 行中心对齐");
        // 总宽 = max(100,140) + 14 + max(160,110) + 14 + 80; 总高 = max(40,70,50) + 14 + max(90,30)。
        assert_near(out.size[0], 140.0 + 14.0 + 160.0 + 14.0 + 80.0, "网格总宽");
        assert_near(out.size[1], 70.0 + 14.0 + 90.0, "网格总高");

        // 项数少于 cols 时不被空列撑大。
        let two = run(Kind::Grid { cols: Some(5) }, &items[..2], [10.0, 10.0]);
        assert_centered_bbox(&two, &sizes[..2]);
        assert_near(two.size[0], 100.0 + 10.0 + 160.0, "空尾列不撑大外接框");
    }

    #[test]
    fn stack_column_and_align_columns_top_and_shift() {
        let col_items = [(id(1), [180.0, 40.0]), (id(2), [120.0, 70.0]), (id(3), [220.0, 50.0])];
        let col = stack_column(&col_items, 12.0);
        assert_centered_bbox(&col, &col_items);
        assert_clear(&col, &col_items, 12.0);
        for &(cid, _) in &col_items {
            assert_near(pos_of(&col, cid.0 as u8)[0], 0.0, "竖列各项 x=0 居中");
        }
        assert_near(col.size[0], 220.0, "竖列宽取最宽项");
        assert_near(col.size[1], 40.0 + 12.0 + 70.0 + 12.0 + 50.0, "竖列总高");

        let boxes = [(id(10), [220.0, 160.0]), (id(11), [260.0, 300.0]), (id(12), [200.0, 110.0])];
        let mut board = align_columns_top(&boxes, 24.0);
        assert_centered_bbox(&board, &boxes);
        assert_clear(&board, &boxes, 24.0);
        assert_near(board.size[0], 220.0 + 24.0 + 260.0 + 24.0 + 200.0, "列并排总宽");
        assert_near(board.size[1], 300.0, "列并排总高取最高列");
        let top0 = pos_of(&board, 10)[1] - 160.0 / 2.0;
        let top1 = pos_of(&board, 11)[1] - 300.0 / 2.0;
        let top2 = pos_of(&board, 12)[1] - 110.0 / 2.0;
        assert_near(top0, top1, "各列顶边对齐");
        assert_near(top1, top2, "各列顶边对齐");
        assert_near(top0, -board.size[1] / 2.0, "顶边位于整体外接框顶部");

        let before = board.clone();
        shift(&mut board, [100.0, -50.0]);
        assert_eq!(board.size, before.size);
        for (after_p, before_p) in board.positions.iter().zip(before.positions.iter()) {
            assert_eq!(after_p.0, before_p.0);
            assert_near(after_p.1[0], before_p.1[0] + 100.0, "shift x");
            assert_near(after_p.1[1], before_p.1[1] - 50.0, "shift y");
        }
    }
}
