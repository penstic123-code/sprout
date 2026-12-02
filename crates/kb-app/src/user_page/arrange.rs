//! 页面上拖一块、拉角改大小的规则（design/views.md「排版」）：纯函数，只看页面坐标的矩形。
//! 松手（和拖着时的预览）都吸到 `[page] grid` 的格子上、夹在页面整宽里、不小于 `[page] min` 格；
//! 压到别的块就把它们往下推（kb-layout `push_down`，连锁）。画和提交用同一个函数，看到的就是落下的。

use kb_command::PageSettings;
use kb_domain::Id;
use kb_layout::place::{push_down, Rect};

/// 页面坐标的矩形 [x0, y0, x1, y1]。
pub type Box4 = [f64; 4];

/// 拖的是整块还是右下角。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Move,
    Resize,
}

/// 手里那块此刻按手的位移算出的样子（不吸格子：拖着的那块跟着手走）。
pub fn raw(mode: Mode, start: Box4, delta: [f64; 2]) -> Box4 {
    match mode {
        Mode::Move => [start[0] + delta[0], start[1] + delta[1], start[2] + delta[0], start[3] + delta[1]],
        Mode::Resize => [start[0], start[1], start[2] + delta[0], start[3] + delta[1]],
    }
}

/// 吸到格子上：左上角就近取格，宽高取整格（至少 min 格、不超出整宽），整块夹在页面里、不高过页顶。
pub fn snap(r: Box4, cfg: &PageSettings) -> Box4 {
    let g = cfg.grid;
    let cols = (cfg.width / g).floor();
    let w = ((r[2] - r[0]) / g).round().clamp(cfg.min[0], cols);
    let h = ((r[3] - r[1]) / g).round().max(cfg.min[1]);
    let x = (r[0] / g).round().clamp(0.0, cols - w);
    let y = (r[1] / g).round().max(0.0);
    [x * g, y * g, (x + w) * g, (y + h) * g]
}

/// 落下 `target` 后别的块（`others`，不含手里那块）在哪：压到的往下推，没压到的原地。
pub fn settle(target: Box4, others: &[(Id, Box4)]) -> Vec<(Id, Box4)> {
    let rect = |b: &Box4| Rect { c: [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], s: [b[2] - b[0], b[3] - b[1]] };
    let all: Vec<(Id, Rect)> = others.iter().map(|(id, b)| (*id, rect(b))).collect();
    // 块是贴着格子排的，相邻的边正好碰上：gap = 0 时碰边不算压到。
    let moved = push_down(rect(&target), &all, 0.0);
    others
        .iter()
        .map(|(id, b)| match moved.iter().find(|(m, _)| m == id) {
            Some((_, c)) => (*id, [b[0], c[1] - (b[3] - b[1]) / 2.0, b[2], c[1] + (b[3] - b[1]) / 2.0]),
            None => (*id, *b),
        })
        .collect()
}

/// 内容是空的块收成一行矮条：`low` 里的块高度改成 `row`，再把它们下面（横向有重叠）的块整体上移同样的距离，
/// 块之间原来的间隔不变。只改画出来的版面，不写回页面（块一有内容就回到原来的高度）。
pub fn squeeze(rects: &mut [(Id, Box4)], low: &dyn Fn(Id) -> bool, row: f64) {
    let orig: Vec<Box4> = rects.iter().map(|(_, b)| *b).collect();
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_by(|a, b| orig[*a][1].total_cmp(&orig[*b][1]));
    let mut done: Vec<usize> = Vec::new();
    for i in order {
        let o = orig[i];
        // 上面（原先整个在它上头、横向有重叠）的每块挪了 s，它就该挪 s 才保住原来的间隔；取挪得最少的那份，才不会压到哪一块。
        let top = done
            .iter()
            .filter(|&&j| orig[j][3] <= o[1] && orig[j][0] < o[2] && o[0] < orig[j][2])
            .map(|&j| rects[j].1[3] + (o[1] - orig[j][3]))
            .fold(f64::NEG_INFINITY, f64::max);
        let top = if top.is_finite() { top } else { o[1] };
        let h = if low(rects[i].0) { row.min(o[3] - o[1]) } else { o[3] - o[1] };
        rects[i].1 = [o[0], top, o[2], top + h];
        done.push(i);
    }
}
