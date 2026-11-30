//! "功能 × 皮肤"矩阵的假数据：行 = 功能，列 = 皮肤，每格一张卡，实例覆盖换成这一列的皮肤。
//! 内容和实验室 lab/archive/old-canvas/data.js 的 makeWall 一样（同样的词表、同样的 hash32 取词、同样的 id），
//! 所以两边同一风格的矩阵截图可以逐格对照。只给离屏截图用（`kb-app --style-shots`）。

use std::collections::HashMap;

use kb_domain::{Id, Instance, Node, Relation, RelationKind, Snapshot, Status};
use kb_scene::noise::hash32;

const TERMS: &[&str] = &["梯度", "注意力", "贝叶斯", "特征值", "记忆宫殿", "叙事弧", "光合作用", "边际效用", "格律", "红移", "留白", "和声", "美拉德反应", "现象学", "语法树", "板块漂移", "景深", "纳什均衡", "突触", "扦插"];
const EN: &[&str] = &["gradient", "attention", "Bayes", "eigenvalue", "method of loci", "story arc", "photosynthesis", "marginal utility", "meter", "redshift", "negative space", "harmony", "Maillard", "phenomenology", "syntax tree", "plate drift", "depth of field", "Nash equilibrium", "synapse", "cutting"];
const BODIES: &[&str] = &["通过反复调整连接权重来学习。", "先写下最朴素的版本，再看哪里不对。", "把一件事讲给外行听，讲不清的地方就是没懂。", "函数在某点上升最快的方向。", "每天只记，不整理；整理留给晚上。", "同一个现象，换个尺度看就是另一回事。", "这里和上周读到的那条能连起来。"];
const QUESTIONS: &[&str] = &["为什么梯度会消失？", "这个结论在小样本下还成立吗？", "两者的因果方向是哪边？", "有没有反例？", "它和熵是什么关系？"];
const QUOTES: &[&str] = &["反向传播只是链式法则的一次高效应用。", "简单的东西，往往最难做到。", "地图不是疆域。", "写作是思考的延续。"];
const SOURCES: &[&str] = &["《深度学习》第 6 章", "读书笔记", "讲座记录", "一封旧信"];
const FORMULAS: &[&str] = &["w ← w − η · ∂L/∂w", "P(A|B) = P(B|A)P(A)/P(B)", "Av = λv", "E = mc²", "H = −Σ p log p"];
const TODOS: &[&str] = &["推导一次反向传播", "手算两层网络", "调学习率做实验", "整理本周摘录", "重读第三章"];

/// 实验室的功能顺序（lab/archive/old-canvas/kinds.js）。
pub const KINDS: [&str; 10] = ["note", "concept", "question", "todo", "quote", "definition", "image", "formula", "topic", "group"];
/// 格子间距（世界单位），同 lab/archive/old-canvas/data.js。
pub const CELL: [f64; 2] = [320.0, 290.0];
const TINTS: [&str; 6] = ["fog", "sage", "clay", "lilac", "oat", "rose"];

fn rnd(i: u32) -> f64 {
    hash32(i) as f64 / 4_294_967_296.0
}

fn pick(arr: &[&'static str], i: u32) -> &'static str {
    arr[(rnd(i) * arr.len() as f64) as usize]
}

/// 一格的标题、正文（正文里用 Markdown 写清单、公式、图片、来源、副标题，kb-scene 认得出来）和子节点数。
fn content(kind: &str, i: u32) -> (String, String, usize) {
    let t = pick(TERMS, i + 1);
    let title = match kind {
        "question" => pick(QUESTIONS, i + 2).to_string(),
        "quote" => format!("关于{t}"),
        "image" => format!("{t}示意图"),
        "todo" => "本周练习".to_string(),
        _ => t.to_string(),
    };
    let body = if kind == "quote" { pick(QUOTES, i + 3) } else { pick(BODIES, i + 3) };
    let sub = EN[TERMS.iter().position(|x| *x == t).unwrap_or(0)];
    let items: Vec<String> = (0..3).map(|j| format!("- [{}] {}", if j == 0 { "x" } else { " " }, pick(TODOS, i * 3 + j))).collect();
    let count = 3 + (rnd(i + 6) * 30.0) as usize;
    let md = match kind {
        "todo" => items.join("\n"),
        "quote" => format!("{body}\n— {}", pick(SOURCES, i + 4)),
        "definition" => format!("*{sub}*\n{body}"),
        "image" => "![](示意图.png)".to_string(),
        "formula" => format!("$$ {} $$", pick(FORMULAS, i + 5)),
        "topic" => String::new(),
        _ => body.to_string(),
    };
    (title, md, if matches!(kind, "topic" | "group") { count } else { 0 })
}

/// 矩阵快照和它的世界范围 [x0, y0, x1, y1]（同 lab 的 bounds）。
pub fn snapshot(skins: &[&str]) -> (Snapshot, [f64; 4]) {
    let mut snap = Snapshot { rev: 1, nodes: HashMap::new(), instances: Vec::new(), regions: HashMap::new(), relations: Vec::new(), ..Snapshot::default() };
    let mut extra = 1_000_000u128;
    for (r, kind) in KINDS.iter().enumerate() {
        for (col, skin) in skins.iter().enumerate() {
            let id = Id(100_000 + r as u128 * 100 + col as u128);
            let (title, body, children) = content(kind, (r * 7 + col) as u32);
            snap.nodes.insert(id, Node { id, kind: kind.to_string(), status: Status::Draft, title, body, aliases: vec![] });
            // 数量来自包含关系：挂上几个不摆出来的子节点。
            for _ in 0..children {
                let child = Id(extra);
                extra += 1;
                snap.nodes.insert(child, Node { id: child, kind: "note".into(), status: Status::Draft, title: String::new(), body: String::new(), aliases: vec![] });
                snap.relations.push(Relation::new(id, child, RelationKind::Contains));
            }
            let style = format!("skin = \"{skin}\"\ntint = \"{}\"", TINTS[(r + col) % 6]);
            let pos = [col as f64 * CELL[0], r as f64 * CELL[1]];
            snap.instances.push(Instance { id, node: id, region: Id(0), parent: None, pos, size: None, style: Some(style), pad: None, z: None });
        }
    }
    let bounds = [-CELL[0] * 1.6, -CELL[1], (skins.len() as f64 - 0.5) * CELL[0], (KINDS.len() as f64 - 0.5) * CELL[1]];
    (snap, bounds)
}
