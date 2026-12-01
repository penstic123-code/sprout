//! 假数据，只给性能测试用（`kb-app --fake`）：平时画的是知识库里的真实数据。默认 2000 个节点（`--nodes N` 改数量）分在六个区域（六种色板）。
//! `snapshot`：有层级的库（design/space-build.md）——每个区域一个主题枢纽在根空间，里面一层分支枢纽、再一层小枢纽、最里面是卡，
//! `instance.parent` 和框里的局部坐标都填好（和命令层 settle 之后一样），包含关系跟着父级；再连一些框里的线和跨框的线。
//! `flat`：没整理过的平铺库（没有包含关系、全在根空间），量全景平移最坏的情况。
//! 卡有的穿便签皮肤、有的穿胶囊皮肤。

use std::collections::HashMap;

use kb_domain::{Id, Instance, Node, Region, Relation, RelationKind, Snapshot, Status};

/// 默认节点数；一万节点的性能基准用 `--nodes 10000`。
pub const COUNT: usize = 2000;
const TINTS: [&str; 6] = ["fog", "sage", "clay", "lilac", "oat", "rose"];
const REGION_NAMES: [&str; 6] = ["读书", "项目", "生活", "研究", "写作", "旅行"];
/// 普通节点的类型和权重（中心主题、导图节点另外放）。
const KINDS: [(&str, u32); 5] = [("note", 3), ("idea", 3), ("task", 2), ("quote", 2), ("source", 2)];
/// 网格间距（世界单位）和区域之间的空隙（格数）。
const CELL: [f64; 2] = [300.0, 240.0];

/// 平铺库每个区域中心附近几张导图节点（概念卡）。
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
fn cell_pos(r: usize, side: i32, x: i32, y: i32) -> [f64; 2] {
    let origin = [(r % 3) as f64 * (side + 4) as f64, (r / 3) as f64 * (side + 4) as f64];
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

/// 区域边长（格数）：格子比节点多约两成，区域边缘参差但不挤。
fn side(per_region: usize) -> i32 {
    ((per_region as f64 * 1.2).sqrt().ceil() as i32).max(3)
}

pub fn flat(count: usize) -> Snapshot {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut snap = Snapshot::default();
    let per_region = count / TINTS.len();
    let side = side(per_region.max(count - per_region * (TINTS.len() - 1)));
    let mid = side / 2;
    // 每个区域按离中心的距离排格子：最近的是中心主题，接着一圈导图节点，再往外是卡片。
    // 距离上加一点随机，区域边缘参差，不是整齐的八边形。
    let mut ragged = Rng(7);
    let mut keyed: Vec<(i32, (i32, i32))> = (0..side)
        .flat_map(|y| (0..side).map(move |x| (x, y)))
        .map(|(x, y)| ((x - mid).pow(2) * 9 + (y - mid).pow(2) * 16 + ragged.below(400) as i32, (x, y)))
        .collect();
    keyed.sort();
    let cells: Vec<(i32, i32)> = keyed.into_iter().map(|(_, c)| c).collect();
    let mut n = 0;
    for r in 0..TINTS.len() {
        let region = id(1, r);
        let first = cell_pos(r, side, 0, 0);
        let last = cell_pos(r, side, side, side);
        snap.regions.insert(region, Region {
            id: region,
            name: REGION_NAMES[r].into(),
            bounds: [first[0], first[1], last[0], last[1]],
            style: Some(format!("tint = \"{}\"", TINTS[r])),
            page: None,
        });
        let count = if r == TINTS.len() - 1 { count - n } else { per_region };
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
            snap.nodes.insert(node, Node { id: node, kind: kind.into(), status: Status::Draft, title, body: BODIES[rng.below(BODIES.len())].into(), aliases: vec![] });
            let jitter = [(rng.unit() - 0.5) * CELL[0] * 0.25, (rng.unit() - 0.5) * CELL[1] * 0.2];
            let p = cell_pos(r, side, x, y);
            snap.instances.push(Instance {
                id: id(3, n),
                node,
                region,
                parent: None,
                pos: if j == 0 { p } else { [p[0] + jitter[0], p[1] + jitter[1]] },
                size: None,
                style: alt_skin(kind, &mut rng),
                pad: None,
                z: None,
            });
            grid.insert((x, y), node);
            n += 1;
        }
        // 连线：节点各连一个相邻的（平铺库没有包含关系）。
        for &(x, y) in cells.iter().skip(BRANCHES + 1).take(count) {
            let Some(&from) = grid.get(&(x, y)) else { continue };
            let (dx, dy) = [(1, 0), (0, 1), (1, 1), (-1, 1)][rng.below(4)];
            if let Some(&to) = grid.get(&(x + dx, y + dy)).filter(|_| rng.below(10) < 6) {
                snap.relations.push(Relation::new(from, to, RelationKind::Semantic("related".into())));
            }
        }
    }
    // Snapshot::instance 按 id 二分查找：实例必须按 id 排好（真库由 kb-store 排）。
    snap.instances.sort_by_key(|i| i.id);
    snap
}

/// 有层级的一棵：节点、实例、子项。
struct Tree {
    node: Id,
    inst: Id,
    kids: Vec<Tree>,
}

/// 框里的子项排成网格，格子按最大的子项定（框比卡大），中心在局部原点；返回这一棵在父级里大约占多大。
/// 只用来排开，真正的框大小由 kb-layout 现算。
fn place(t: &Tree, g: kb_layout::space::Geometry, out: &mut HashMap<Id, [f64; 2]>) -> [f64; 2] {
    if t.kids.is_empty() {
        return g.slot;
    }
    let sizes: Vec<[f64; 2]> = t.kids.iter().map(|k| place(k, g, out)).collect();
    let cols = (t.kids.len() as f64).sqrt().ceil() as usize;
    let rows = t.kids.len().div_ceil(cols);
    let cell = [0, 1].map(|a| sizes.iter().map(|z| z[a]).fold(0.0, f64::max) * 1.15);
    for (i, k) in t.kids.iter().enumerate() {
        let (x, y) = ((i % cols) as f64 - (cols - 1) as f64 / 2.0, (i / cols) as f64 - (rows - 1) as f64 / 2.0);
        out.insert(k.inst, [x * cell[0], y * cell[1]]);
    }
    [cols as f64 * cell[0] * g.scale + 2.0 * g.pad, rows as f64 * cell[1] * g.scale + 2.0 * g.pad]
}

pub fn snapshot(count: usize) -> Snapshot {
    let g = crate::vault::default_space().geometry;
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut snap = Snapshot::default();
    let per = count / TINTS.len();
    // 每层分几支：主题 → f 个分支 → 每支 f 个小枢纽 → 卡，三层枢纽、四层实例。
    let f = ((per as f64).cbrt().round() as usize).max(2);
    let mut n = 0usize;
    let mut roots = Vec::new();
    let mut fresh = |snap: &mut Snapshot, rng: &mut Rng, kind: &str, title: String| {
        let node = id(2, n);
        let body = BODIES[rng.below(BODIES.len())].into();
        snap.nodes.insert(node, Node { id: node, kind: kind.into(), status: Status::Draft, title, body, aliases: vec![] });
        n += 1;
        Tree { node, inst: id(3, n - 1), kids: Vec::new() }
    };
    let word = |rng: &mut Rng| format!("{}{}", WORDS[rng.below(WORDS.len())], TAILS[rng.below(TAILS.len())]);
    for r in 0..TINTS.len() {
        let budget = if r == TINTS.len() - 1 { count - per * (TINTS.len() - 1) } else { per };
        let leaves = budget.saturating_sub(1 + f + f * f).max(f * f);
        let mut topic = fresh(&mut snap, &mut rng, "topic", REGION_NAMES[r].into());
        for _ in 0..f {
            let t = word(&mut rng);
            let mut branch = fresh(&mut snap, &mut rng, "concept", t);
            for _ in 0..f {
                let t = word(&mut rng);
                branch.kids.push(fresh(&mut snap, &mut rng, "concept", t));
            }
            topic.kids.push(branch);
        }
        for i in 0..leaves {
            let (kind, t) = (pick_kind(&mut rng), word(&mut rng));
            let leaf = fresh(&mut snap, &mut rng, kind, t);
            topic.kids[i % f].kids[(i / f) % f].kids.push(leaf);
        }
        roots.push(topic);
    }
    // 位置：每棵从里往外排；根空间里六个主题排成 3 × 2，间距按最大的一棵。
    let mut pos = HashMap::new();
    let sizes: Vec<[f64; 2]> = roots.iter().map(|t| place(t, g, &mut pos)).collect();
    let cell = [0, 1].map(|a| sizes.iter().map(|z| z[a]).fold(0.0, f64::max) * 1.3);
    for (r, t) in roots.iter().enumerate() {
        let c = [(r % 3) as f64 * cell[0], (r / 3) as f64 * cell[1]];
        pos.insert(t.inst, c);
        let region = id(1, r);
        snap.regions.insert(region, Region {
            id: region,
            name: REGION_NAMES[r].into(),
            bounds: [c[0] - cell[0] / 2.0, c[1] - cell[1] / 2.0, c[0] + cell[0] / 2.0, c[1] + cell[1] / 2.0],
            style: Some(format!("tint = \"{}\"", TINTS[r])),
            page: None,
        });
    }
    // 实例和包含关系（跟着父级）；卡之间：同一个小枢纽里连相邻的（框里的线），偶尔连到别的小枢纽（跨框，合成粗线）。
    let mut leaves: Vec<(usize, Id)> = Vec::new();
    fn walk(t: &Tree, parent: Option<&Tree>, r: usize, pos: &HashMap<Id, [f64; 2]>, snap: &mut Snapshot, leaves: &mut Vec<(usize, Id)>, rng: &mut Rng, group: usize) {
        let kind = snap.nodes[&t.node].kind.clone();
        snap.instances.push(Instance { id: t.inst, node: t.node, region: id(1, r), parent: parent.map(|p| p.inst), pos: pos[&t.inst], size: None, style: alt_skin(&kind, rng), pad: None, z: None });
        if let Some(p) = parent {
            snap.relations.push(Relation::new(p.node, t.node, RelationKind::Contains));
        }
        if t.kids.is_empty() && parent.is_some() {
            leaves.push((group, t.node));
        }
        for (i, k) in t.kids.iter().enumerate() {
            walk(k, Some(t), r, pos, snap, leaves, rng, group * 64 + i);
        }
    }
    for (r, t) in roots.iter().enumerate() {
        walk(t, None, r, &pos, &mut snap, &mut leaves, &mut rng, r + 1);
    }
    for w in 1..leaves.len() {
        let ((ga, a), (gb, b)) = (leaves[w - 1], leaves[w]);
        if ga == gb && rng.below(10) < 6 {
            snap.relations.push(Relation::new(a, b, RelationKind::Semantic("related".into())));
        }
        if rng.below(12) == 0 {
            let (_, c) = leaves[rng.below(leaves.len())];
            if c != b {
                snap.relations.push(Relation::new(b, c, RelationKind::Semantic("related".into())));
            }
        }
    }
    // Snapshot::instance 按 id 二分查找：实例必须按 id 排好（真库由 kb-store 排）。
    snap.instances.sort_by_key(|i| i.id);
    snap
}

/// 假数据挂组件用的区域：id 最小的那个（`regions` 是散列表，取第一个每次不同）。
fn first_region(snap: &Snapshot) -> Id {
    snap.regions.keys().min().copied().unwrap_or(Id(0))
}

/// 视图的假数据（视图截图、基准用，design/views.md）：每张不是主题的卡写上 due（today 前后几天）、done（每三张一张做完）、
/// area（工作 / 生活）、est（数字）；再在 at 放两个视图组件：今天的待办（存好的查询 today × 列表）、工作（`area eq 工作` × 表格，
/// 拖进来的卡会写上 area）。返回两个组件的 id（列表、表格）。
pub fn with_views(snap: &mut Snapshot, at: [f64; 2], today: chrono::NaiveDate) -> [Id; 2] {
    let mut ids: Vec<Id> = snap.nodes.values().filter(|n| n.kind != "topic").map(|n| n.id).collect();
    ids.sort();
    for (i, node) in ids.into_iter().enumerate() {
        let due = today + chrono::Days::new((i % 9) as u64) - chrono::Days::new(4);
        let mut props = vec![("due".to_string(), due.format("%Y-%m-%d").to_string()), ("area".into(), if i % 2 == 0 { "工作" } else { "生活" }.into()), ("est".into(), (i % 5 + 1).to_string())];
        if i % 3 == 0 {
            props.push(("done".into(), "true".into()));
        }
        snap.props.insert(node, props);
    }
    let region = first_region(snap);
    let list = r#"{"title":"今天","query":{"view":"today"},"show":"list"}"#;
    let table = r#"{"title":"工作","query":{"filter":[{"key":"area","op":"eq","value":"工作"}],"sort":[{"key":"due"}]},"show":"table","columns":["due","est","done"]}"#;
    let out = [id(9, 0), id(9, 1)];
    for (k, (data, dx)) in [(list, -200.0), (table, 260.0)].into_iter().enumerate() {
        snap.components.insert(out[k], kb_domain::Component { id: out[k], kind: kb_domain::view::KIND.into(), region, parent: None, pos: [at[0] + dx, at[1]], size: None, z: 0.0, data: data.into() });
    }
    out
}

/// 在 at 左右放看板（按 stage 分列）、画廊（最近更新的）、四象限三个视图，每张卡加上 stage、urgency、importance
/// （离屏截图看 VW4 的三种画法）。先跑 `with_views`（due、area……），这里只往上加。返回三个组件 id：看板、画廊、四象限。
pub fn with_plan_views(snap: &mut Snapshot, at: [f64; 2]) -> [Id; 3] {
    const STAGES: [&str; 3] = ["想做", "在做", "做完"];
    let mut rng = Rng(0x5eed_4a11);
    // 按 id 排好再挨个加，每次跑出来一样（props 是散列表，遍历顺序不定）。
    let mut ids: Vec<Id> = snap.props.keys().copied().collect();
    ids.sort();
    for (i, id) in ids.iter().enumerate() {
        let props = snap.props.get_mut(id).expect("刚从表里取的键");
        props.push(("stage".into(), STAGES[i % 3].into()));
        // 不是每张都排过：每七张有一张没写 u、v，落在两根轴的交点。
        if i % 7 != 3 {
            props.push(("urgency".into(), format!("{:.2}", rng.unit())));
            props.push(("importance".into(), format!("{:.2}", rng.unit())));
        }
    }
    let region = first_region(snap);
    let board = r#"{"title":"进度","query":{"group":"stage"},"show":"board"}"#;
    let gallery = r#"{"title":"最近","query":{"sort":[{"key":"updated","desc":true}]},"show":"gallery"}"#;
    let matrix = r#"{"title":"四象限","query":{"filter":[{"key":"done","op":"ne","value":"true"}]},"show":"matrix"}"#;
    let out = [id(9, 2), id(9, 3), id(9, 4)];
    for (k, (data, dx)) in [(board, -820.0), (gallery, 0.0), (matrix, 760.0)].into_iter().enumerate() {
        snap.components.insert(out[k], kb_domain::Component { id: out[k], kind: kb_domain::view::KIND.into(), region, parent: None, pos: [at[0] + dx, at[1]], size: None, z: 0.0, data: data.into() });
    }
    out
}

/// 在 at 放一个目标树视图（离屏截图看 VW6）：两个长期、四个中期、几个短期和待办，层级用包含关系，第一个长期写了颜色，
/// 第二个没写（按 id 取设置里的颜色）；待办有的做完了，目标卡就有进度。返回视图组件 id。
pub fn with_goal_tree(snap: &mut Snapshot, at: [f64; 2]) -> Id {
    // (标题, horizon, 父的下标, 属性)：horizon 空 = 待办。
    const GOALS: [(&str, &str, Option<usize>, &[(&str, &str)]); 14] = [
        ("成为能独立出书的作者", "long", None, &[("color", "violet")]),
        ("身体比去年好", "long", None, &[]),
        ("读完 24 本书", "mid", Some(0), &[]),
        ("年终长文 6,000 字", "mid", Some(0), &[]),
        ("每周跑 3 次", "mid", Some(1), &[]),
        ("体重回到 65", "mid", Some(1), &[]),
        ("本月读完《百年孤独》", "short", Some(2), &[]),
        ("列出长文提纲", "short", Some(3), &[]),
        ("写第一节", "", Some(7), &[("done", "true")]),
        ("写第二节", "", Some(7), &[("done", "false")]),
        ("周二跑 5 公里", "", Some(4), &[("done", "true")]),
        ("周四跑 5 公里", "", Some(4), &[("done", "true")]),
        ("周六跑 8 公里", "", Some(4), &[]),
        ("记一周饮食", "short", Some(5), &[]),
    ];
    let ids: Vec<Id> = (0..GOALS.len()).map(|i| id(10, i)).collect();
    for (i, (title, horizon, parent, props)) in GOALS.iter().enumerate() {
        snap.nodes.insert(ids[i], Node { id: ids[i], kind: "note".into(), status: Status::Draft, title: (*title).into(), body: String::new(), aliases: vec![] });
        let mut list: Vec<(String, String)> = props.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
        if !horizon.is_empty() {
            list.push(("horizon".into(), (*horizon).into()));
        }
        if !list.is_empty() {
            snap.props.insert(ids[i], list);
        }
        if let Some(p) = parent {
            snap.relations.push(Relation::new(ids[*p], ids[i], RelationKind::Contains));
        }
    }
    let region = first_region(snap);
    let view = id(9, 5);
    let data = r#"{"title":"目标","query":{"view":"goals"},"show":"tree"}"#;
    snap.components.insert(view, kb_domain::Component { id: view, kind: kb_domain::view::KIND.into(), region, parent: None, pos: at, size: None, z: 0.0, data: data.into() });
    view
}

/// 主页的假数据（`--shots home`，样张 `?s=home&v=j`）：今天要做的前几张带上时刻、其中一张做完，再在第一块白板上放四个进度组件。
/// 先跑 `with_views`（due、done 已经写好）。
pub fn with_home(snap: &mut Snapshot, today: chrono::NaiveDate) {
    let day = today.format("%Y-%m-%d").to_string();
    let mut ids: Vec<Id> = snap.props.keys().copied().collect();
    ids.sort();
    let mut times = ["09:30", "14:00"].into_iter();
    for id in ids {
        let props = snap.props.get_mut(&id).expect("刚从表里取的键");
        if let Some((_, due)) = props.iter_mut().find(|(k, v)| k == "due" && *v == day) {
            if let Some(t) = times.next() {
                *due = format!("{day}T{t}");
            }
        }
    }
    let region = first_region(snap);
    let bars = [("置身事内", 4, 9), ("设计心理学", 6, 12), ("年终长文", 1, 3), ("11 月跑量", 38, 60)];
    for (i, (title, done, total)) in bars.into_iter().enumerate() {
        let data = format!(r#"{{"title":"{title}","track":"learning","state":"practicing","done":{done},"total":{total}}}"#);
        let cid = id(9, 10 + i);
        snap.components.insert(cid, kb_domain::Component { id: cid, kind: kb_domain::progress::KIND.into(), region, parent: None, pos: [0.0, 0.0], size: None, z: 0.0, data });
    }
}

/// 在 at 并排放月历、日历（一天）、时间线三个视图（离屏截图看 VW5，每个宽 1400）：每四张卡里一张改成有时刻的事件
/// （`due` 带时刻、`end` 在同一天晚一个半小时，日子撒在今天前后各两周，其中一部分落在今天），其余照旧。先跑 `with_views`（due、area……）。
/// 返回三个组件 id：月历、日历、时间线。
pub fn with_time_views(snap: &mut Snapshot, at: [f64; 2], today: chrono::NaiveDate) -> [Id; 3] {
    let mut ids: Vec<Id> = snap.props.keys().copied().collect();
    ids.sort();
    for (i, id) in ids.iter().enumerate().filter(|(i, _)| i % 4 == 1) {
        // 每八张里一张落在今天（日历那一天看得见东西），其余撒开。
        let off = if i % 8 == 1 { 0 } else { (i % 28) as i64 - 14 };
        let day = (today + chrono::Duration::days(off)).format("%Y-%m-%d").to_string();
        let (h, m) = (8 + i % 10, if i % 2 == 0 { 0 } else { 30 });
        let t = h * 60 + m + 90;
        let props = snap.props.get_mut(id).expect("刚从表里取的键");
        props.retain(|(k, _)| k != "due");
        props.push(("due".into(), format!("{day} {h:02}:{m:02}")));
        props.push(("end".into(), format!("{day} {:02}:{:02}", t / 60, t % 60)));
    }
    let region = first_region(snap);
    let q = r#""query":{"filter":[{"key":"due","op":"exists"}]}"#;
    let out = [id(9, 6), id(9, 7), id(9, 8)];
    let views = [
        format!(r#"{{"title":"本月",{q},"show":"calendar","span":"month"}}"#),
        format!(r#"{{"title":"今天",{q},"show":"calendar","span":"day"}}"#),
        format!(r#"{{"title":"时间线",{q},"show":"timeline","span":"month"}}"#),
    ];
    for (k, data) in views.into_iter().enumerate() {
        snap.components.insert(out[k], kb_domain::Component { id: out[k], kind: kb_domain::view::KIND.into(), region, parent: None, pos: [at[0] + (k as f64 - 1.0) * 1400.0, at[1]], size: None, z: 0.0, data });
    }
    out
}
