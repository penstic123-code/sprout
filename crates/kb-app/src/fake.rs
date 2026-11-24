//! 假数据：2000 个节点分在六个区域（六种色板），每个区域一个中心主题（圆）、一圈导图节点（胶囊），
//! 其余是卡片和便签（有些想法穿便签皮肤、有些任务穿胶囊皮肤）；再连一些线。P2 有了存储就换成真快照，这个文件删掉。

use std::collections::HashMap;

use kb_domain::{Id, Instance, Node, Region, Relation, RelationKind, Snapshot, Status};

const COUNT: usize = 2000;
const TINTS: [&str; 6] = ["fog", "sage", "clay", "lilac", "oat", "rose"];
const REGION_NAMES: [&str; 6] = ["读书", "项目", "生活", "研究", "写作", "旅行"];
/// 普通节点的类型和权重（中心主题、导图节点另外放）。
const KINDS: [(&str, u32); 5] = [("note", 3), ("idea", 3), ("task", 2), ("quote", 2), ("source", 2)];
/// 网格间距（世界单位）和区域之间的空隙（格数）。
const CELL: [f64; 2] = [300.0, 240.0];
const SIDE: i32 = 19;
const BRANCHES: usize = 8;

const WORDS: [&str; 24] = [
    "语义缩放", "每日整理", "读书笔记", "渲染管线", "知识地图", "会议纪要", "灵感", "发版检查", "图布局", "输入法",
    "京都行程", "手绘笔触", "色彩搭配", "版本回放", "关系白板", "卡片盒", "写作提纲", "周回顾", "实验记录", "Rust 小结",
    "Graph layout", "Weekly review", "Design notes", "Reading list",
];
const TAILS: [&str; 8] = ["草稿", "要点", "问题", "第二版", "想法", "清单", "摘要", "复盘"];
const BODIES: [&str; 4] = [
    "左边聊天，右边白板。缩小是点，放大原地变成卡片，位置不跳。",
    "先记下来，每天整理一次；原始材料保留，整理结果另存。Markdown is the single source of truth.",
    "线条要轻，颜色要柔和，低饱和；整条线微微不平，不要细碎的抖动。",
    "三个实验都过了：版本组合、中文输入法、高分屏文字。下一步是存储和命令层。",
];

/// 确定性的随机数（xorshift），每次运行生成同样的数据，截图可以对比。
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn id(kind: u128, i: usize) -> Id {
    Id((kind << 96) | i as u128)
}

/// 第 r 个区域里网格 (x, y) 的中心。区域排成 3 × 2。
fn cell_pos(r: usize, x: i32, y: i32) -> [f64; 2] {
    let origin = [(r % 3) as f64 * (SIDE + 4) as f64, (r / 3) as f64 * (SIDE + 4) as f64];
    [(origin[0] + x as f64) * CELL[0], (origin[1] + y as f64) * CELL[1]]
}

/// 同一功能穿不同皮肤（plan.md 5.2a）：一部分想法穿便签，一部分任务穿胶囊。
fn alt_skin(kind: &str, rng: &mut Rng) -> Option<String> {
    let skin = match kind {
        "idea" => "note",
        "task" => "pill",
        _ => return None,
    };
    (rng.below(4) == 0).then(|| format!("skin = \"{skin}\""))
}

/// 按权重随机挑一种普通类型。
fn pick_kind(rng: &mut Rng) -> &'static str {
    let total: u32 = KINDS.iter().map(|k| k.1).sum();
    let mut w = rng.below(total as usize) as u32;
    for (kind, weight) in KINDS {
        if w < weight {
            return kind;
        }
        w -= weight;
    }
    KINDS[0].0
}

/// 整块白板的中心（总览时对准这里）。
pub fn middle(snap: &Snapshot) -> [f64; 2] {
    let b = snap.regions.values().map(|r| r.bounds).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |a, b| {
        [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
    });
    [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]
}

/// 第一个区域的中心主题（开窗时对准这里）。
pub fn center(snap: &Snapshot) -> [f64; 2] {
    let topic = snap.instances.iter().find(|i| snap.nodes[&i.node].kind == "topic");
    topic.map_or([0.0, 0.0], |i| i.pos)
}

pub fn snapshot() -> Snapshot {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut snap = Snapshot::default();
    let per_region = COUNT / TINTS.len();
    let mid = SIDE / 2;
    // 每个区域按离中心的距离排格子：最近的是中心主题，接着一圈导图节点，再往外是卡片。
    // 距离上加一点随机，区域边缘参差，不是整齐的八边形。
    let mut ragged = Rng(7);
    let mut keyed: Vec<(i32, (i32, i32))> = (0..SIDE)
        .flat_map(|y| (0..SIDE).map(move |x| (x, y)))
        .map(|(x, y)| ((x - mid).pow(2) * 9 + (y - mid).pow(2) * 16 + ragged.below(400) as i32, (x, y)))
        .collect();
    keyed.sort();
    let cells: Vec<(i32, i32)> = keyed.into_iter().map(|(_, c)| c).collect();
    let mut n = 0;
    for r in 0..TINTS.len() {
        let region = id(1, r);
        let first = cell_pos(r, 0, 0);
        let last = cell_pos(r, SIDE, SIDE);
        snap.regions.insert(region, Region {
            id: region,
            name: REGION_NAMES[r].into(),
            bounds: [first[0], first[1], last[0], last[1]],
            style: Some(format!("tint = \"{}\"", TINTS[r])),
        });
        let count = if r == TINTS.len() - 1 { COUNT - n } else { per_region };
        let mut grid: HashMap<(i32, i32), Id> = HashMap::new();
        for (j, &(x, y)) in cells.iter().take(count).enumerate() {
            let kind = match j {
                0 => "topic",
                j if j <= BRANCHES => "concept",
                _ => pick_kind(&mut rng),
            };
            let node = id(2, n);
            let title = match kind {
                "topic" => REGION_NAMES[r].to_string(),
                _ => format!("{}{}", WORDS[rng.below(WORDS.len())], TAILS[rng.below(TAILS.len())]),
            };
            snap.nodes.insert(node, Node { id: node, kind: kind.into(), status: Status::Draft, title, body: BODIES[rng.below(BODIES.len())].into() });
            let jitter = [(rng.unit() - 0.5) * CELL[0] * 0.25, (rng.unit() - 0.5) * CELL[1] * 0.2];
            let p = cell_pos(r, x, y);
            snap.instances.push(Instance {
                id: id(3, n),
                node,
                region,
                parent: None,
                pos: if j == 0 { p } else { [p[0] + jitter[0], p[1] + jitter[1]] },
                size: None,
                style: alt_skin(kind, &mut rng),
            });
            grid.insert((x, y), node);
            n += 1;
        }
        // 连线：中心主题连每个导图节点；其余节点各连一个相邻的。
        let topic = grid[&cells[0]];
        for &c in cells.iter().skip(1).take(BRANCHES) {
            snap.relations.push(Relation { from: topic, to: grid[&c], kind: RelationKind::Contains });
        }
        for &(x, y) in cells.iter().skip(BRANCHES + 1).take(count) {
            let Some(&from) = grid.get(&(x, y)) else { continue };
            let (dx, dy) = [(1, 0), (0, 1), (1, 1), (-1, 1)][rng.below(4)];
            if let Some(&to) = grid.get(&(x + dx, y + dy)).filter(|_| rng.below(10) < 6) {
                snap.relations.push(Relation { from, to, kind: RelationKind::Semantic("related".into()) });
            }
        }
    }
    snap
}
