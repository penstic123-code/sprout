//! 第一次打开空知识库时写进一套演示笔记（assets/demo/notes.txt，格式见文件开头）。
//! 全部走命令层：create → place → style → connect，和用户、AI、命令行用的是同一条路。
//! 排法：每个区域一棵树，中心主题在上，分支排成一行，每个分支的卡片两列往下排。

use kb_command::{Ctx, Engine};
use kb_domain::Actor;
use serde_json::{json, Value};

const TEXT: &str = include_str!("../../../assets/demo/notes.txt");
/// 一张卡占的格子（世界单位，比主题里卡片的 220 × 150 留出空隙）。
const CELL: [f64; 2] = [260.0, 200.0];
/// 一个分支占几列格子（两列卡片 + 半格空隙）。
const BRANCH_COLS: f64 = 2.5;
/// 区域排成几列，区域之间隔多远（世界单位）。
const REGION_COLS: usize = 3;
const REGION_STEP: [f64; 2] = [3600.0, 2400.0];

struct Card {
    kind: String,
    title: String,
    body: String,
    /// （类型, 目标标题）
    links: Vec<(String, String)>,
}

struct Region {
    name: String,
    tint: String,
    /// 第一张是中心主题。
    cards: Vec<Card>,
}

fn parse() -> Vec<Region> {
    let mut out: Vec<Region> = Vec::new();
    for line in TEXT.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if let Some(head) = line.strip_prefix("= ") {
            let (name, tint) = head.split_once(" | ").expect("区域行：= 名字 | 色板");
            out.push(Region { name: name.into(), tint: tint.into(), cards: Vec::new() });
            continue;
        }
        let mut parts = line.split(" | ");
        let (kind, title) = parts.next().and_then(|h| h.split_once(' ')).expect("卡片行：功能 标题 | 正文");
        let body = parts.next().unwrap_or_default().to_string();
        let links = parts
            .next()
            .map(|l| l.split(", ").filter_map(|r| r.split_once(':')).map(|(t, to)| (t.into(), to.into())).collect())
            .unwrap_or_default();
        out.last_mut().expect("卡片要写在区域行下面").cards.push(Card { kind: kind.into(), title: title.into(), body, links });
    }
    out
}

/// 每张卡的位置，和它归属的分支（中心主题、分支本身归中心主题；中心主题没有）。
fn layout(r: usize, cards: &[Card]) -> Vec<([f64; 2], Option<usize>)> {
    let origin = [(r % REGION_COLS) as f64 * REGION_STEP[0], (r / REGION_COLS) as f64 * REGION_STEP[1]];
    let branches = cards.iter().filter(|c| c.kind == "concept").count() as f64;
    let width = branches * BRANCH_COLS * CELL[0];
    let mut out = vec![([origin[0] + width / 2.0, origin[1]], None)];
    let (mut branch, mut col, mut row) = (0, -1.0, 0.0);
    for (i, c) in cards.iter().enumerate().skip(1) {
        if c.kind == "concept" {
            branch = i;
            col += 1.0;
            row = 0.0;
            let x = origin[0] + (col * BRANCH_COLS + 1.0) * CELL[0];
            out.push(([x, origin[1] + 1.5 * CELL[1]], Some(0)));
        } else {
            let k = row as usize;
            let x = origin[0] + (col * BRANCH_COLS + 0.5 + (k % 2) as f64) * CELL[0];
            let y = origin[1] + (3.0 + (k / 2) as f64) * CELL[1];
            out.push(([x, y], Some(branch)));
            row += 1.0;
        }
    }
    out
}

fn exec(engine: &Engine, commands: Vec<Value>) -> Vec<Value> {
    if commands.is_empty() {
        return Vec::new();
    }
    let out = engine.exec("batch", json!({ "commands": commands }), &Ctx::new(Actor::User)).expect("写演示笔记失败");
    out["results"].as_array().cloned().unwrap_or_default()
}

pub fn seed(engine: &Engine) {
    let regions = parse();
    let all: Vec<&Card> = regions.iter().flat_map(|r| &r.cards).collect();
    let made = exec(engine, all.iter().map(|c| json!({ "name": "create", "args": { "title": c.title, "kind": c.kind, "body": c.body } })).collect());
    let ids: Vec<String> = made.iter().map(|o| o["id"].as_str().expect("create 返回 id").to_string()).collect();

    // 每张卡在 ids 里的序号；同一批里两次 place 到一个新区域会建两个区域，所以先放中心主题（建出区域），再放其余。
    let mut at = 0;
    let mut topics = Vec::new();
    let mut rest = Vec::new();
    let mut parents: Vec<(usize, usize)> = Vec::new();
    for (r, region) in regions.iter().enumerate() {
        for (j, (pos, parent)) in layout(r, &region.cards).into_iter().enumerate() {
            let place = json!({ "name": "place", "args": { "node": ids[at + j], "region": region.name, "pos": pos } });
            if j == 0 { topics.push(place) } else { rest.push(place) }
            if let Some(p) = parent {
                parents.push((at + p, at + j));
            }
        }
        at += region.cards.len();
    }
    let placed = exec(engine, topics);
    exec(engine, rest);
    let tints = regions.iter().zip(&placed).map(|(r, p)| json!({ "name": "style", "args": { "target": p["region"], "style": format!("tint = \"{}\"", r.tint) } }));
    exec(engine, tints.collect());

    // 关系写在出发那篇笔记里；一次操作里同一篇只能改一次，所以按"每篇的第 k 条"分批。
    let index = |title: &str| all.iter().position(|c| c.title == title).unwrap_or_else(|| panic!("演示数据里没有：{title}"));
    let mut edges: Vec<(usize, usize, String)> = parents.into_iter().map(|(p, c)| (p, c, "child".to_string())).collect();
    for (i, c) in all.iter().enumerate() {
        edges.extend(c.links.iter().map(|(ty, to)| (i, index(to), ty.clone())));
    }
    let mut round = vec![0usize; all.len()];
    let mut batches: Vec<Vec<Value>> = Vec::new();
    for (from, to, ty) in edges {
        let k = round[from];
        round[from] += 1;
        batches.resize_with(batches.len().max(k + 1), Vec::new);
        batches[k].push(json!({ "name": "connect", "args": { "from": ids[from], "to": ids[to], "type": ty } }));
    }
    for b in batches {
        exec(engine, b);
    }
}
