//! `cargo run --example synth -- <空文件夹> [cards=10000] [dry=true] [layout=nested levels=5]`：写一个假知识库给多层枢纽量性能、给实验室看样（design/space.md）。
//! 造测试数据用，直接写库，不走命令层，所以是 example 而不是用户命令。
//! 结构像真的：大类 → 中类 → 小类一层层套，卡的关系大多连在同一小类里，少数跨到同一中类、同一大类，
//! 再撒一点随便连的噪声；另有几张"连接多的卡"被一大片卡连着。一部分关系是 AI 的建议（带把握）。
//! 默认只写卡和关系（一次写入），不摆白板。`layout=nested` 另建 Region "main"，按大类 → 中类 → 小类 → 细类 → 卡一层层建 group 枢纽卡和框
//! （`levels` = 连卡一起几层，2..=5），卡带正文，给"一张大地图"量性能用（design/map.md 第 10 节）。同样的参数每次生成同样的库。
//! `dry=true` 不写文件，直接在内存里算一遍多层枢纽并报时（十万张写文件太慢，量性能用它）。

use std::collections::HashMap;
use std::time::Instant;

use kb_domain::{Actor, Change, Id, Instance, Node, Note, Operation, Region, Relation, RelationKind, RelationStatus, Snapshot, Source, Status};
use kb_ai::{pivot_map, Settings};
use kb_graph::{Member, Pivot};
use kb_domain::Store;
use kb_store::Vault;

const AREAS: [&str; 8] = ["读书", "项目", "生活", "研究", "写作", "旅行", "健康", "工具"];
const WORDS: [&str; 24] = [
    "语义缩放", "每日整理", "渲染管线", "知识地图", "会议纪要", "灵感", "发版检查", "图布局", "输入法", "手绘笔触", "色彩搭配", "版本回放",
    "卡片盒", "写作提纲", "周回顾", "实验记录", "预算", "睡眠", "跑步", "京都", "咖啡", "访谈", "数据库", "检索",
];
const TAILS: [&str; 8] = ["草稿", "要点", "问题", "第二版", "想法", "清单", "摘要", "复盘"];
/// 每个大类分几个中类、每个中类分几个小类；小类的卡数在这个范围里随机。
const MIDS: usize = 6;
const LEAVES: usize = 6;
const LEAF_CARDS: (usize, usize) = (6, 30);
/// 每张卡连几条确认的关系、几条建议；连到哪里的比例（同小类、同中类、同大类，其余是噪声），按千分比。
const LINKS: (usize, usize) = (1, 4);
const SUGGESTS: (usize, usize) = (0, 2);
const REACH: [u64; 3] = [700, 900, 970];
/// 每一千张卡几张"连接多的卡"，每张被多少张同大类的卡连着。
const HUBS_PER_K: usize = 1;
const HUB_FANS: (usize, usize) = (40, 150);

/// 一个枢纽的"纯度"至少多少才算对上真的主题：最多的那个真主题占它全部卡的比例。
const PURE: f64 = 0.8;

/// 和生成时的真分类对一对（只在 `dry=true` 报）：每层多少个、最上层几个、中心卡枢纽占第 0 层的比例、
/// 第 0 层有多少个基本同属一个小类、最上层有多少个基本同属一个大类。
fn report(pivots: &[Pivot], place: &[Place], leaves: usize, areas: usize) -> String {
    // 每个枢纽收的卡：下层在前，直接累加。
    let mut cards: Vec<Vec<usize>> = Vec::with_capacity(pivots.len());
    for p in pivots {
        let mut all = vec![];
        for m in &p.members {
            match m {
                Member::Card(c) => all.push((c.0 & 0xFFFF_FFFF) as usize),
                Member::Pivot(q) => all.extend_from_slice(&cards[*q]),
            }
        }
        cards.push(all);
    }
    let pure = |p: usize, of: &dyn Fn(&Place) -> usize| {
        let mut count: HashMap<usize, usize> = HashMap::new();
        cards[p].iter().for_each(|i| *count.entry(of(&place[*i])).or_default() += 1);
        count.values().max().copied().unwrap_or(0) as f64 >= PURE * cards[p].len() as f64
    };
    let levels = pivots.iter().map(|p| p.level + 1).max().unwrap_or(0);
    let per_level: Vec<String> = (0..levels).map(|l| pivots.iter().filter(|p| p.level == l).count().to_string()).collect();
    let low: Vec<usize> = (0..pivots.len()).filter(|k| pivots[*k].level == 0).collect();
    let top: Vec<usize> = (0..pivots.len()).filter(|k| pivots[*k].parent.is_none()).collect();
    let pct = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
    let hubs = low.iter().filter(|k| pivots[**k].centre.is_some()).count();
    let leaf_ok = low.iter().filter(|k| pure(**k, &|p| p.leaf)).count();
    let area_ok = top.iter().filter(|k| pure(**k, &|p| p.area)).count();
    // 每层基本同属一个大类的比例：真大类比一屏多时，最上层必然是几个大类并在一起，看中间那层才知道分得对不对。
    let area_per_level: Vec<String> = (0..levels)
        .map(|l| {
            let at: Vec<usize> = (0..pivots.len()).filter(|k| pivots[*k].level == l).collect();
            format!("{:.0}%", pct(at.iter().filter(|k| pure(**k, &|p| p.area)).count(), at.len()))
        })
        .collect();
    format!(
        "{levels} 层，每层 {}；最上层 {}（真大类 {areas}，真小类 {leaves}）；中心卡枢纽占第 0 层 {:.0}%；第 0 层基本同属一个小类 {:.0}%；最上层基本同属一个大类 {:.0}%；每层同属一个大类 {}",
        per_level.join("/"),
        top.len(),
        pct(hubs, low.len()),
        pct(leaf_ok, low.len()),
        pct(area_ok, top.len()),
        area_per_level.join("/")
    )
}

/// 细类里放几张卡（小类按这个范围切开）。
const FINE_CARDS: (usize, usize) = (3, 8);
/// 兄弟之间留的空（世界单位）：框名要有地方放。
const GAP: f64 = 80.0;
/// 嵌套库里卡的正文（近看才画得到字，量出来的开销才像真的）。
const BODIES: [&str; 4] = [
    "左边聊天，右边白板。缩小是点，放大原地变成卡片，位置不跳。",
    "先记下来，每天整理一次；原始材料保留，整理结果另存。Markdown is the single source of truth.",
    "线条要轻，颜色要柔和，低饱和；整条线微微不平，不要细碎的抖动。",
    "三个实验都过了：版本组合、中文输入法、高分屏文字。下一步是存储和命令层。",
];

/// 嵌套里的一项：一张卡（`notes` 下标）或一个区域（名字、子项）。
enum Tree {
    Card(usize),
    Group(String, Vec<Tree>),
}

/// 按各层的分类号把卡（已经按分类顺序排着）一层层切成区域；`keys` 空了就是卡。
fn group(cards: &[usize], keys: &[Vec<usize>], depth: usize) -> Vec<Tree> {
    let Some((key, rest)) = keys.split_first() else { return cards.iter().map(|&i| Tree::Card(i)).collect() };
    cards
        .chunk_by(|a, b| key[*a] == key[*b])
        .map(|c| {
            let k = key[c[0]];
            let name = match depth {
                0 => format!("{} {k}", AREAS[k % AREAS.len()]),
                _ => format!("{} {} {k}", WORDS[(k * 5 + depth) % WORDS.len()], TAILS[(k + depth) % TAILS.len()]),
            };
            Tree::Group(name, group(c, rest, depth + 1))
        })
        .collect()
}

/// 子项按顺序一行行排（货架装箱）：行宽按总面积定成接近 16 : 10 的横屏，每行高取这一行最高的；整块居中在局部原点。
/// 返回每个子项的中心和整个框大约多大（只用来排开，真正的框大小打开时由 kb-layout 现算）。
/// 不用"按最大子项定格子"：子框大小差几倍时空白一层层乘上去，地图九成多是空的，量出来的屏上密度不像真的。
fn pack(sizes: &[[f64; 2]], pad: f64) -> (Vec<[f64; 2]>, [f64; 2]) {
    let area: f64 = sizes.iter().map(|z| (z[0] + GAP) * (z[1] + GAP)).sum();
    let width = (area * 1.6).sqrt().max(sizes.iter().map(|z| z[0]).fold(0.0, f64::max));
    let mut at = Vec::with_capacity(sizes.len());
    let (mut x, mut y, mut row, mut wide) = (0.0, 0.0, 0.0_f64, 0.0_f64);
    for z in sizes {
        if x > 0.0 && x + z[0] > width {
            (x, y, row) = (0.0, y + row + GAP, 0.0);
        }
        at.push([x + z[0] / 2.0, y + z[1] / 2.0]);
        wide = wide.max(x + z[0]);
        x += z[0] + GAP;
        row = row.max(z[1]);
    }
    let size = [wide, y + row];
    at.iter_mut().for_each(|p| *p = [p[0] - size[0] / 2.0, p[1] - size[1] / 2.0]);
    (at, size.map(|v| v + 2.0 * pad))
}

struct Nest {
    cards: Vec<Option<Note>>,
    changes: Vec<Change>,
    region: Id,
    geometry: kb_layout::space::Geometry,
    instances: usize,
    groups: usize,
}

/// 排好了里面、还没定自己位置的一项（节点和实例已起好号）。
struct Placed {
    node: Id,
    inst: Id,
    size: [f64; 2],
}

impl Nest {
    fn instance(&mut self, p: &Placed, pos: [f64; 2], parent: Option<Id>) {
        let i = Instance { id: p.inst, node: p.node, region: self.region, parent, pos, size: None, style: None, pad: None, z: None };
        self.changes.push(Change::Instance { before: None, after: Some(i) });
    }

    /// 从里往外排一项：子项的位置在这里定下并写出，自己的位置留给外面一层定。
    fn build(&mut self, t: Tree) -> Placed {
        let inst = Id(0x5EEE_0000_0000_0000_0000_0000_0000_0000 | self.instances as u128);
        self.instances += 1;
        match t {
            Tree::Card(i) => {
                let note = self.cards[i].take().expect("每张卡只放一次");
                let node = note.node.id;
                self.changes.push(Change::Note { before: None, after: Some(note) });
                Placed { node, inst, size: self.geometry.slot }
            }
            Tree::Group(name, kids) => {
                let node = Id(0x5EEF_0000_0000_0000_0000_0000_0000_0000 | self.groups as u128);
                self.groups += 1;
                let built: Vec<Placed> = kids.into_iter().map(|k| self.build(k)).collect();
                let sizes: Vec<[f64; 2]> = built.iter().map(|p| p.size.map(|v| v * self.geometry.scale)).collect();
                let (at, size) = pack(&sizes, self.geometry.pad);
                let mut relations: Vec<Relation> = built.iter().map(|p| Relation::new(node, p.node, RelationKind::Contains)).collect();
                relations.sort_by_key(|r| r.to);
                for (p, pos) in built.iter().zip(at) {
                    self.instance(p, pos, Some(inst));
                }
                let note = Note { node: Node { id: node, kind: "group".into(), status: Status::Confirmed, title: name, body: String::new(), aliases: vec![] }, relations, props: vec![] };
                self.changes.push(Change::Note { before: None, after: Some(note) });
                // 整个框 = 框身 + 顶上的名字版面（kb-layout 的几何），上一层按整个框排，邻居才不会压到名字。
                Placed { node, inst, size: [size[0], size[1] + self.geometry.band(size)] }
            }
        }
    }
}

/// 把写好关系的卡摆成一张大地图：返回整份改动（区域、笔记、实例）。
fn nested(mut notes: Vec<Note>, place: &[Place], levels: usize) -> Result<Vec<Change>, String> {
    // 单独一个随机数：不动默认库的内容。
    let mut rng = Rng(0x1234_5678_9ABC_DEF1);
    for note in &mut notes {
        let lines = rng.range((1, 3));
        note.node.body = (0..lines).map(|_| BODIES[rng.range((0, BODIES.len() - 1))]).collect::<Vec<_>>().join("\n\n");
    }
    // 细类：每个小类的卡按顺序切成几小份。
    let (mut fine, mut left, mut next) = (Vec::with_capacity(place.len()), 0, 0);
    for (i, p) in place.iter().enumerate() {
        if left == 0 || (i > 0 && place[i - 1].leaf != p.leaf) {
            left = rng.range(FINE_CARDS);
            next += 1;
        }
        left -= 1;
        fine.push(next - 1);
    }
    let keys = [place.iter().map(|p| p.area).collect(), place.iter().map(|p| p.mid).collect(), place.iter().map(|p| p.leaf).collect(), fine];
    let geometry = kb_command::Settings::load(None)?.space.geometry();
    let region = Id(0x5EE0_0000_0000_0000_0000_0000_0000_0001);
    let n = notes.len();
    let mut nest = Nest { cards: notes.into_iter().map(Some).collect(), changes: vec![], region, geometry, instances: 0, groups: 0 };
    let roots: Vec<Placed> = group(&(0..n).collect::<Vec<_>>(), &keys[..levels - 1], 0).into_iter().map(|t| nest.build(t)).collect();
    let (at, size) = pack(&roots.iter().map(|p| p.size).collect::<Vec<_>>(), geometry.pad);
    for (p, pos) in roots.iter().zip(at) {
        nest.instance(p, pos, None);
    }
    println!("{levels} 层：{} 个区域框、{} 个实例，地图约 {:.0} × {:.0}", nest.groups, nest.instances, size[0], size[1]);
    let bounds = [-size[0] / 2.0, -size[1] / 2.0, size[0] / 2.0, size[1] / 2.0];
    let mut changes = vec![Change::Region { before: None, after: Some(Region { id: region, name: "main".into(), bounds, style: None, page: None }) }];
    changes.append(&mut nest.changes);
    Ok(changes)
}

/// 确定性的随机数（xorshift）。
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn range(&mut self, (lo, hi): (usize, usize)) -> usize {
        lo + (self.next() % (hi - lo + 1) as u64) as usize
    }
}

/// 卡 i 在哪个小类、中类、大类（都是全局编号）。
struct Place {
    leaf: usize,
    mid: usize,
    area: usize,
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let dir = argv.first().ok_or("用法：synth <空文件夹> [cards=10000] [dry=true]")?;
    let arg = |k: &str| argv[1..].iter().find_map(|a| a.strip_prefix(k)?.strip_prefix('='));
    let n = arg("cards").map_or(Ok(10_000), str::parse::<usize>).map_err(|e| e.to_string())?;
    let dry = arg("dry") == Some("true");
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    // 先切小类：一个个小类往下排，排满 n 张为止；小类按顺序归中类、大类。
    let mut place = Vec::with_capacity(n);
    let mut leaf = 0;
    while place.len() < n {
        let size = rng.range(LEAF_CARDS).min(n - place.len());
        let mid = leaf / LEAVES;
        place.extend((0..size).map(|_| Place { leaf, mid, area: mid / MIDS }));
        leaf += 1;
    }
    let (mut by_leaf, mut by_mid, mut by_area) = (vec![vec![]; leaf], vec![vec![]; leaf / LEAVES + 1], vec![vec![]; (leaf / LEAVES) / MIDS + 1]);
    for (i, p) in place.iter().enumerate() {
        by_leaf[p.leaf].push(i);
        by_mid[p.mid].push(i);
        by_area[p.area].push(i);
    }
    let id = |i: usize| Id(0x5EED_0000_0000_0000_0000_0000_0000_0000 | i as u128);
    let mut notes: Vec<Note> = (0..n)
        .map(|i| {
            let p = &place[i];
            let title = format!("{} · {} {}", AREAS[p.area % AREAS.len()], WORDS[(p.mid * 7 + p.leaf) % WORDS.len()], TAILS[i % TAILS.len()]);
            Note { node: Node { id: id(i), kind: "note".into(), status: Status::Confirmed, title: format!("{title} {i}"), body: String::new(), aliases: vec![] }, relations: vec![], props: vec![] }
        })
        .collect();
    let pick = |i: usize, rng: &mut Rng| {
        let p = &place[i];
        let roll = rng.next() % 1000;
        let pool = if roll < REACH[0] { &by_leaf[p.leaf] } else if roll < REACH[1] { &by_mid[p.mid] } else if roll < REACH[2] { &by_area[p.area] } else { return (rng.next() % n as u64) as usize };
        pool[(rng.next() % pool.len() as u64) as usize]
    };
    for i in 0..n {
        for _ in 0..rng.range(LINKS) {
            let j = pick(i, &mut rng);
            if j != i {
                notes[i].relations.push(Relation::new(id(i), id(j), RelationKind::Semantic("related".into())));
            }
        }
        for _ in 0..rng.range(SUGGESTS) {
            let j = pick(i, &mut rng);
            if j != i {
                let confidence = 0.5 + (rng.next() % 50) as f32 / 100.0;
                let source = Source { by: Actor::Ai, model: Some("synth".into()), confidence, evidence: String::new(), version: String::new() };
                notes[i].relations.push(Relation { from: id(i), to: id(j), kind: RelationKind::Semantic("related".into()), status: RelationStatus::Suggested, source: Some(source), note: None });
            }
        }
    }
    let hubs = (n * HUBS_PER_K / 1000).max(1);
    for h in 0..hubs {
        let hub = (rng.next() % n as u64) as usize;
        let area = &by_area[place[hub].area];
        notes[hub].node.title = format!("{} 总览 {h}", AREAS[place[hub].area % AREAS.len()]);
        for _ in 0..rng.range(HUB_FANS) {
            let fan = area[(rng.next() % area.len() as u64) as usize];
            if fan != hub {
                notes[fan].relations.push(Relation::new(id(fan), id(hub), RelationKind::Semantic("related".into())));
            }
        }
    }
    for note in &mut notes {
        note.relations.sort_by_key(|r| r.to);
        note.relations.dedup_by(|a, b| a.to == b.to);
    }
    let edges: usize = notes.iter().map(|n| n.relations.len()).sum();
    if dry {
        let mut snap = Snapshot::default();
        for note in notes {
            snap.relations.extend(note.relations);
            snap.nodes.insert(note.node.id, note.node);
        }
        let s = Settings::load(None)?.pivot;
        let t = Instant::now();
        let map = pivot_map(&snap, &s);
        println!("{n} 张卡、{edges} 条关系：{} 个枢纽，用时 {:.2} 秒", map.pivots.len(), t.elapsed().as_secs_f64());
        println!("{}", report(&map.pivots, &place, leaf, by_area.len()));
        return Ok(());
    }
    let changes = match arg("layout") {
        None => notes.into_iter().map(|note| Change::Note { before: None, after: Some(note) }).collect(),
        Some("nested") => {
            let levels = arg("levels").map_or(Ok(5), str::parse::<usize>).map_err(|e| e.to_string())?;
            if !(2..=5).contains(&levels) {
                return Err("levels 只能是 2..=5".into());
            }
            nested(notes, &place, levels)?
        }
        Some(other) => return Err(format!("不认识 layout={other}")),
    };
    let op = Operation { id: format!("synth-{n}"), actor: Actor::Cli, session: None, expected_rev: None, undoes: Vec::new(), changes };
    Vault::open(std::path::Path::new(dir)).map_err(|e| e.to_string())?.apply(op).map_err(|e| e.to_string())?;
    println!("写了 {n} 张卡、{edges} 条关系、{hubs} 张连接多的卡；{leaf} 个小类");
    Ok(())
}
