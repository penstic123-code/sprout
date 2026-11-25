//! `cargo run --example synth -- <空文件夹> [cards=10000] [dry=true]`：写一个假知识库给多层枢纽量性能、给实验室看样（design/space.md）。
//! 造测试数据用，直接写库，不走命令层，所以是 example 而不是用户命令。
//! 结构像真的：大类 → 中类 → 小类一层层套，卡的关系大多连在同一小类里，少数跨到同一中类、同一大类，
//! 再撒一点随便连的噪声；另有几张"连接多的卡"被一大片卡连着。一部分关系是 AI 的建议（带把握）。
//! 只写卡和关系（一次写入），不摆白板。同样的参数每次生成同样的库。
//! `dry=true` 不写文件，直接在内存里算一遍多层枢纽并报时（十万张写文件太慢，量性能用它）。

use std::collections::HashMap;
use std::time::Instant;

use kb_domain::{Actor, Change, Id, Node, Note, Operation, Relation, RelationKind, RelationStatus, Snapshot, Source, Status};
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
    let changes = notes.into_iter().map(|note| Change::Note { before: None, after: Some(note) }).collect();
    let op = Operation { id: format!("synth-{n}"), actor: Actor::Cli, session: None, expected_rev: None, undoes: None, changes };
    Vault::open(std::path::Path::new(dir)).map_err(|e| e.to_string())?.apply(op).map_err(|e| e.to_string())?;
    println!("写了 {n} 张卡、{edges} 条关系、{hubs} 张连接多的卡；{leaf} 个小类");
    Ok(())
}
